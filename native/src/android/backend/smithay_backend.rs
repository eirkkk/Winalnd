
fn cpu_read_dmabuf(fd: i32, offset: usize, stride: usize, width: usize, height: usize) -> Option<Vec<u8>> {
    const MAX_BYTES: usize = 64 * 1024 * 1024;
    let map_len = offset.checked_add(stride.checked_mul(height)?)?;
    if map_len == 0 || map_len > MAX_BYTES {
        return None;
    }
    let pixel_cap = width.checked_mul(height)?.checked_mul(4)?;
    if pixel_cap == 0 || pixel_cap > MAX_BYTES {
        return None;
    }
    let row_bytes = width.checked_mul(4)?;
    if row_bytes > stride {
        return None;
    }
    let ptr = unsafe {
        libc::mmap(std::ptr::null_mut(), map_len,
                   libc::PROT_READ, libc::MAP_SHARED, fd, 0)
    };
    if ptr == libc::MAP_FAILED {
        log::warn!("dmabuf CPU fallback mmap FAILED fd={} map_len={}", fd, map_len);
        return None;
    }
    let mut pixels = Vec::with_capacity(pixel_cap);
    unsafe {
        let base = (ptr as *const u8).add(offset);
        for row in 0..height {
            let src = base.add(row * stride);
            for col in 0..width {
                let p = src.add(col * 4);
                pixels.push(*p);           // R
                pixels.push(*p.add(1));    // G
                pixels.push(*p.add(2));    // B
                pixels.push(255);          // A (force opaque)
            }
        }
        libc::munmap(ptr, map_len);
    }
    if pixels.is_empty() { None } else { Some(pixels) }
}

/// Compile + link one program, verifying COMPILE_STATUS/LINK_STATUS.
/// Returns None (with error log) instead of storing an invalid program
/// that would draw black frames silently.
unsafe fn compile_program(vs_src: &str, fs_src: &str, name: &str) -> Option<u32> {
    unsafe {
        let vs = gl::CreateShader(gl::VERTEX_SHADER);
        let c_vs = std::ffi::CString::new(vs_src).unwrap();
        gl::ShaderSource(vs, 1, &c_vs.as_ptr(), std::ptr::null());
        gl::CompileShader(vs);
        let mut ok: gl::types::GLint = 0;
        gl::GetShaderiv(vs, gl::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut log = vec![0u8; 512];
            gl::GetShaderInfoLog(vs, 512, std::ptr::null_mut(), log.as_mut_ptr());
            log::error!("GL program {}: vertex compile failed", name);
            gl::DeleteShader(vs);
            return None;
        }
        let fs = gl::CreateShader(gl::FRAGMENT_SHADER);
        let c_fs = std::ffi::CString::new(fs_src).unwrap();
        gl::ShaderSource(fs, 1, &c_fs.as_ptr(), std::ptr::null());
        gl::CompileShader(fs);
        gl::GetShaderiv(fs, gl::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            log::error!("GL program {}: fragment compile failed", name);
            gl::DeleteShader(fs);
            gl::DeleteShader(vs);
            return None;
        }
        let program = gl::CreateProgram();
        gl::AttachShader(program, vs);
        gl::AttachShader(program, fs);
        gl::BindAttribLocation(program, 0, std::ffi::CString::new("aPos").unwrap().as_ptr());
        gl::BindAttribLocation(program, 1, std::ffi::CString::new("aTex").unwrap().as_ptr());
        gl::LinkProgram(program);
        gl::GetProgramiv(program, gl::LINK_STATUS, &mut ok);
        gl::DeleteShader(fs);
        gl::DeleteShader(vs);
        if ok == 0 {
            log::error!("GL program {}: link failed", name);
            gl::DeleteProgram(program);
            return None;
        }
        Some(program as u32)
    }
}

/// Render multiple surfaces in a single GLES pass with proper compositing.
/// The caller owns the state (on the compositor thread) and passes it by reference.
pub fn composite_multi(state: &mut AndroidSmithayState, surfaces: &[RenderItem]) {
    if surfaces.is_empty() {
        return;
    }

    let n_shm = surfaces.iter().filter(|s| matches!(s, RenderItem::Shm { .. })).count();
    let n_dmabuf = surfaces.iter().filter(|s| matches!(s, RenderItem::DmaBuf { .. })).count();
    log::debug!("composite_multi: {} surfaces ({} SHM, {} DMA-BUF), render_active={}",
        surfaces.len(), n_shm, n_dmabuf,
        crate::android::backend::wayland::engine_timing::is_rendering_active());

    if !crate::android::backend::wayland::engine_timing::is_rendering_active() {
        log::warn!("composite_multi: rendering not active, skipping");
        return;
    }

    let (display, surface, context, physical_sw, physical_sh, logical_sw, logical_sh) = {
        let (display, surface, context) = match (state.egl_display, state.egl_surface, state.egl_context) {
            (Some(d), Some(s), Some(c)) => (d, s, c),
            _ => {
                log::warn!("composite_multi: egl_display/surface/context not ready");
                return;
            }
        };

        let physical_sw = state.surface_size.0 as f32;
        let physical_sh = state.surface_size.1 as f32;
        if physical_sw <= 0.0 || physical_sh <= 0.0 {
            log::warn!("composite_multi: surface_size {}x{} invalid", state.surface_size.0, state.surface_size.1);
            return;
        }
        let scale = state.current_scale.max(0.1);
        let logical_sw = physical_sw / scale;
        let logical_sh = physical_sh / scale;

        if state.gl_program.is_none() {
            let vs_src = "attribute vec2 aPos; attribute vec2 aTex; varying vec2 vTex; void main(){ vTex=aTex; gl_Position=vec4(aPos,0.0,1.0); }";
            let fs_src = "precision mediump float; varying vec2 vTex; uniform sampler2D uTex; void main(){ vec4 c=texture2D(uTex,vTex); gl_FragColor=vec4(c.b,c.g,c.r,1.0); }";
            let fs_cursor_src = "precision mediump float; varying vec2 vTex; uniform sampler2D uTex; void main(){ vec4 c=texture2D(uTex,vTex); gl_FragColor=vec4(c.b,c.g,c.r,c.a); }";
            // P0: alpha source was byte-identical to cursor's — merged, no 5th compile.
            let fs_dmabuf_src = "precision mediump float; varying vec2 vTex; uniform sampler2D uTex; void main(){ vec4 c=texture2D(uTex,vTex); gl_FragColor=vec4(c.r,c.g,c.b,1.0); }";
            let fs_cursor_dmabuf_src = "precision mediump float; varying vec2 vTex; uniform sampler2D uTex; void main(){ vec4 c=texture2D(uTex,vTex); gl_FragColor=vec4(c.r,c.g,c.b,c.a); }";

            unsafe {
                // All five programs incl. dmabuf variants: the old lazy path
                // built only 3/5, leaving dmabuf items with no program on
                // early frames. Failures stay None and are skipped per-item
                // below instead of drawing with a stale program.
                if state.gl_program.is_none() {
                    state.gl_program = compile_program(vs_src, fs_src, "shm");
                }
                if state.gl_cursor_program.is_none() {
                    state.gl_cursor_program = compile_program(vs_src, fs_cursor_src, "cursor");
                }
                if state.gl_dmabuf_program.is_none() {
                    state.gl_dmabuf_program = compile_program(vs_src, fs_dmabuf_src, "dmabuf");
                }
                if state.gl_cursor_dmabuf_program.is_none() {
                    state.gl_cursor_dmabuf_program =
                        compile_program(vs_src, fs_cursor_dmabuf_src, "cursor_dmabuf");
                }
            }
        }

        (display, surface, context, physical_sw, physical_sh, logical_sw, logical_sh)
    };

    unsafe {
        if eglMakeCurrent(display, surface, surface, context) == egl::FALSE {
            log::warn!("composite_multi: eglMakeCurrent failed (egl_error=0x{:x})", eglGetError());
            return;
        }

        log::info!("composite_multi: eglMakeCurrent OK, viewport {}x{}",
            physical_sw as i32, physical_sh as i32);

        gl::Viewport(0, 0, physical_sw as i32, physical_sh as i32);
        gl::ClearColor(0.12, 0.12, 0.18, 1.0);
        gl::Clear(gl::COLOR_BUFFER_BIT);
        gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);

            for item in surfaces {
            let is_dmabuf = matches!(item, RenderItem::DmaBuf { .. });
            // EvictTexture needs no program — process it below regardless.
            // For draw items, resolve the program first: drawing with a
            // stale program from the previous item (wrong swizzle/blend) is
            // worse than skipping one frame when the slot is still None
            // (compile failure).
            let prog: Option<u32> = if matches!(item, RenderItem::EvictTexture(_)) {
                None
            } else if item.is_cursor() {
                if is_dmabuf {
                    state.gl_cursor_dmabuf_program
                } else {
                    state.gl_cursor_program
                }
            } else if is_dmabuf {
                state.gl_dmabuf_program
            } else if matches!(item, RenderItem::Shm { opaque: false, .. }) {
                // P0: alpha shader source is byte-identical to cursor's —
                // share the cursor program instead of a 5th compile.
                state.gl_cursor_program
            } else {
                state.gl_program
            };
            if !matches!(item, RenderItem::EvictTexture(_)) && prog.is_none() {
                log::warn!("composite_multi: no GL program for item, skipping frame quad");
                gl::UseProgram(0);
                state.current_program = 0;
                continue;
            }
            if item.is_cursor() {
                let prog_id = prog.unwrap_or(0);
                // P0: skip redundant state changes (same program twice in
                // a row is the common O,O,O case).
                if prog_id != state.current_program {
                    gl::UseProgram(prog_id);
                    state.current_program = prog_id;
                }
                let want_blend = true;
                if want_blend != state.current_blend {
                    gl::Enable(gl::BLEND);
                    state.current_blend = true;
                }
                gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            } else {
                let use_alpha = matches!(item, RenderItem::Shm { opaque: false, .. });
                let prog_id = prog.unwrap_or(0);
                if prog_id != state.current_program {
                    gl::UseProgram(prog_id);
                    state.current_program = prog_id;
                }
                if use_alpha != state.current_blend {
                    if use_alpha {
                        gl::Enable(gl::BLEND);
                    } else {
                        gl::Disable(gl::BLEND);
                    }
                    state.current_blend = use_alpha;
                }
                if use_alpha {
                    gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
                }
            }

            let (_item_w, _item_h, item_x, item_y, item_scale) = match *item {
                RenderItem::Shm { width, height, x, y, scale, .. } => (width, height, x, y, scale),
                RenderItem::DmaBuf { width, height, x, y, scale, .. } => (width, height, x, y, scale),
                RenderItem::EvictTexture(_) => (0, 0, 0, 0, 1.0),
            };

            match *item {
                RenderItem::EvictTexture(surf_idx) => {
                    // Cache eviction (surface destroyed on producer thread).
                    if let Some(old_key) = state.tex_surface_key.remove(&surf_idx) {
                        if let Some((tex, _, _)) = state.tex_cache.remove(&old_key) {
                            gl::DeleteTextures(1, &tex);
                        }
                    }
                }
                RenderItem::Shm { ref pixels, width, height, cache, stretch, damage, .. } => {
                    // Texture cache: static content reuses its texture.
                    // Lookup is by KEY ONLY (not dimensions): the quad may
                    // legitimately be stretched to arranged geometry newer
                    // than the buffer (post-swap transition) — the cached
                    // pixels are sampled to fill the item's quad.
                    // Cached hit -> rebind only (no CPU copy arrived, no
                    // upload). Miss with pixels -> upload + insert (evicting
                    // the superseded key of the same surface). Miss with
                    // EMPTY pixels (shouldn't happen) -> skip one frame.
                    let mut bound_cached: Option<gl::types::GLuint> = None;
                    let mut fresh_tex: gl::types::GLuint = 0;
                    if cache != 0 {
                        if let Some(&(tex, _cw, _ch)) = state.tex_cache.get(&cache) {
                            bound_cached = Some(tex);
                        }
                    }
                    // Freeze triage (TEMPORARY): per-surface upload census.
                    // kind: full = full upload+insert; sub = sub-box patch;
                    // rebind = cached texture reused, no upload; miss-empty
                    // / submiss = skipped frame. Throttled: every 120th item
                    // per surface (flood-safe).
                    if cache != 0 {
                        let uidx = (cache >> 32) as u32;
                        let un = state.upl_diag.get(&uidx).copied().unwrap_or(0) + 1;
                        state.upl_diag.insert(uidx, un);
                        if un % 120 == 1 {
                            let ukind = if bound_cached.is_some() {
                                match damage {
                                    Some((_, _, dw, dh))
                                        if !pixels.is_empty() && dw > 0 && dh > 0 =>
                                    {
                                        "sub"
                                    }
                                    _ => "rebind",
                                }
                            } else if pixels.is_empty() {
                                "miss-empty"
                            } else if damage.is_some() {
                                "submiss"
                            } else {
                                "full"
                            };
                            log::debug!(
                                "UplDiag idx={} key={} kind={} n={} px={} {}x{} gl={}ns",
                                uidx,
                                cache,
                                ukind,
                                un,
                                pixels.len(),
                                width,
                                height,
                                state
                                    .upl_gl_ns
                                    .get(&uidx)
                                    .map(|(s, c)| if *c > 0 { s / c } else { 0 })
                                    .unwrap_or(0)
                            );
                        }
                    }
                    if let Some(tex) = bound_cached {
                        gl::BindTexture(gl::TEXTURE_2D, tex);
                        // P0: patch the live texture in place (sub-box rows).
                        if let Some((dx, dy, dw, dh)) = damage {
                            if !pixels.is_empty() && dw > 0 && dh > 0 {
                                // Speed triage (TEMPORARY): GL sub-upload ns.
                                let t0 = std::time::Instant::now();
                                gl::TexSubImage2D(
                                    gl::TEXTURE_2D,
                                    0,
                                    dx,
                                    dy,
                                    dw,
                                    dh,
                                    gl::RGBA,
                                    gl::UNSIGNED_BYTE,
                                    pixels.as_ptr() as *const std::ffi::c_void,
                                );
                                let dt = t0.elapsed().as_nanos() as u64;
                                let e = state
                                    .upl_gl_ns
                                    .entry((cache >> 32) as u32)
                                    .or_insert((0, 0));
                                e.0 += dt;
                                e.1 += 1;
                                log::debug!(
                                    "SHM sub-upload {}x{} at {},{}",
                                    dw, dh, dx, dy
                                );
                            }
                        }
                    } else if pixels.is_empty() {
                        // Never silent again: a rebind-miss with empty
                        // pixels skips the surface for this frame AND all
                        // following ones (keys stay "sent") until a fresh
                        // commit changes the key. debug-level (a stuck
                        // surface would log per frame); correlate with
                        // RenderSend queued/dropped lines to prove dispatch.
                        log::debug!(
                            "TEXMISS key={} idx={} (rebind miss + empty pixels, frame skipped)",
                            cache,
                            cache >> 32
                        );
                        continue;
                    } else if damage.is_some() {
                        // SUBMISS: the reused key's texture is gone (evict /
                        // context loss) but pixels are sub-sized — a full
                        // TexImage2D here would read out of bounds. Skip one
                        // frame (hole); damage was consumed so the next
                        // render falls back to full — self-healing, logged.
                        log::warn!("SHM SUBMISS (sub-upload, texture gone) key={}", cache);
                        continue;
                    } else {
                        let mut tex: gl::types::GLuint = 0;
                        gl::GenTextures(1, &mut tex);
                        gl::BindTexture(gl::TEXTURE_2D, tex);
                        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as gl::types::GLint);
                        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as gl::types::GLint);
                        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as gl::types::GLint);
                        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as gl::types::GLint);
                        // Speed triage (TEMPORARY): GL full-upload ns.
                        let t0 = std::time::Instant::now();
                        gl::TexImage2D(
                            gl::TEXTURE_2D, 0, gl::RGBA as gl::types::GLint,
                            width, height, 0, gl::RGBA, gl::UNSIGNED_BYTE,
                            pixels.as_ptr() as *const std::ffi::c_void,
                        );
                        let dt = t0.elapsed().as_nanos() as u64;
                        let e = state
                            .upl_gl_ns
                            .entry((cache >> 32) as u32)
                            .or_insert((0, 0));
                        e.0 += dt;
                        e.1 += 1;
                        let gle = gl::GetError();
                        if gle != gl::NO_ERROR {
                            log::warn!("SHM: glTexImage2D error=0x{:x} ({}x{})", gle, width, height);
                        }
                        // Insert into cache. Bounded by live surfaces: each
                        // surface holds at most one entry (superseded keys
                        // evicted below) and destroy paths queue lossless
                        // EvictTexture items, so no cap is needed — and no
                        // cap means no refusal desync (marked-sent but
                        // never-inserted keys caused permanent skips).
                        if cache != 0 {
                            let idx = (cache >> 32) as u32;
                            if let Some(old) = state.tex_surface_key.insert(idx, cache) {
                                if old != cache {
                                    if let Some((ot, _, _)) = state.tex_cache.remove(&old) {
                                        gl::DeleteTextures(1, &ot);
                                    }
                                }
                            }
                            if let Some((ot, _, _)) = state.tex_cache.insert(cache, (tex, width, height)) {
                                if ot != tex {
                                    gl::DeleteTextures(1, &ot);
                                }
                            }
                        } else {
                            fresh_tex = tex;
                        }
                    }

                    let (logical_w, logical_h) = match stretch {
                        // Stretched quad (layer transition): buffer sampled
                        // to fill the arranged geometry.
                        Some((tw, th)) => (tw as f32, th as f32),
                        None => (width as f32 / item_scale, height as f32 / item_scale),
                    };
                    let x0 = (item_x as f32 / logical_sw) * 2.0 - 1.0;
                    let y0 = 1.0 - (item_y as f32 / logical_sh) * 2.0;
                    let x1 = ((item_x as f32 + logical_w) / logical_sw) * 2.0 - 1.0;
                    let y1 = 1.0 - ((item_y as f32 + logical_h) / logical_sh) * 2.0;

                    let verts: [f32; 16] = [
                        x0, y1, 0.0, 1.0,
                        x1, y1, 1.0, 1.0,
                        x0, y0, 0.0, 0.0,
                        x1, y0, 1.0, 0.0,
                    ];

                    let stride = (4 * std::mem::size_of::<f32>()) as i32;
                    gl::EnableVertexAttribArray(0);
                    gl::VertexAttribPointer(0, 2, gl::FLOAT, gl::FALSE, stride, verts.as_ptr() as *const std::ffi::c_void);
                    gl::EnableVertexAttribArray(1);
                    gl::VertexAttribPointer(1, 2, gl::FLOAT, gl::FALSE, stride, verts.as_ptr().add(2) as *const std::ffi::c_void);
                    gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);
                    let gle2 = gl::GetError();
                    if gle2 != gl::NO_ERROR {
                        log::warn!("SHM: glDrawArrays error=0x{:x} ({}x{} x0={} y0={})", gle2, width, height, x0, y0);
                    }
                    gl::DisableVertexAttribArray(0);
                    gl::DisableVertexAttribArray(1);
                    // Fresh (uncached) textures die here; cached ones live on.
                    if fresh_tex != 0 {
                        gl::DeleteTextures(1, &fresh_tex);
                    }
                }
                RenderItem::DmaBuf { ref fd, fourcc, modifier, offset, stride, width, height, stretch, .. } => {
                    if offset > 0 {
                        log::debug!("dmabuf: KGSL path detected fd={} offset={} (gem_handle={})",
                                    fd.as_raw_fd(), offset, offset >> 12);
                    }

                    let egl_ok = state.egl_create_image_khr.is_some()
                        && state.egl_destroy_image_khr.is_some()
                        && state.gl_egl_image_target_texture_2d_oes.is_some();

                    // P2 TEST HOOK (gated, pre-branch): self-contained GPU-copy
                    // proving cycle for 256x256 XR24 test buffers. Runs
                    // regardless of EGL availability; a missing import path
                    // logs an explicit reason line. Zero behavior change
                    // unless WINLAND_GFX_TEST_COPY=1 or the app-private flag
                    // file exists (both test-only).
                    if (std::env::var("WINLAND_GFX_TEST_COPY").as_deref() == Ok("1")
                        || std::path::Path::new(
                            "/data/data/com.winland.server/files/tmp/WINLAND_GFX_TEST_COPY",
                        )
                        .exists())
                        && width == 256
                        && height == 256
                        && fourcc == 0x34325258
                    {
                        crate::android::gfx::gpu_copy::test_copy_once(
                            display,
                            state.egl_create_image_khr,
                            state.egl_destroy_image_khr,
                            state.gl_egl_image_target_texture_2d_oes,
                            fd.as_raw_fd(),
                            width as u32,
                            height as u32,
                            stride as u32,
                            offset as u32,
                            fourcc,
                        );
                    }

                    // Try EGL import first if available
                    if egl_ok {
                        let (Some(create_image), Some(destroy_image), Some(target_texture)) =
                            (state.egl_create_image_khr, state.egl_destroy_image_khr, state.gl_egl_image_target_texture_2d_oes)
                        else {
                            unreachable!(); // checked above
                        };

                        let fourcc_val = fourcc as i32;
                        let is_valid_modifier = modifier != 0 && modifier != 0x00FFFFFFFFFFFFFF;
                        let has_mods = state.has_dmabuf_import_modifiers && is_valid_modifier;
                        let attribs = if has_mods {
                            vec![
                                EGL_LINUX_DRM_FOURCC_EXT, fourcc_val,
                                EGL_DMA_BUF_PLANE0_FD_EXT, fd.as_raw_fd() as i32,
                                EGL_DMA_BUF_PLANE0_OFFSET_EXT, i32::try_from(offset).unwrap_or(0),
                                EGL_DMA_BUF_PLANE0_PITCH_EXT, stride as i32,
                                EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT, modifier as i32,
                                EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT, (modifier >> 32) as i32,
                                EGL_IMAGE_PRESERVED_KHR, 1,
                                EGL_NONE,
                            ]
                        } else {
                            vec![
                                EGL_LINUX_DRM_FOURCC_EXT, fourcc_val,
                                EGL_DMA_BUF_PLANE0_FD_EXT, fd.as_raw_fd() as i32,
                                EGL_DMA_BUF_PLANE0_OFFSET_EXT, i32::try_from(offset).unwrap_or(0),
                                EGL_DMA_BUF_PLANE0_PITCH_EXT, stride as i32,
                                EGL_IMAGE_PRESERVED_KHR, 1,
                                EGL_NONE,
                            ]
                        };

                        let egl_img = create_image(display, std::ptr::null_mut(), EGL_LINUX_DMA_BUF_EXT, std::ptr::null_mut(), attribs.as_ptr());
                        if !egl_img.is_null() {
                            let mut tex: gl::types::GLuint = 0;
                            gl::GenTextures(1, &mut tex);
                            gl::BindTexture(gl::TEXTURE_2D, tex);
                            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as gl::types::GLint);
                            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as gl::types::GLint);
                            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as gl::types::GLint);
                            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as gl::types::GLint);
                            target_texture(gl::TEXTURE_2D, egl_img);
                            destroy_image(display, egl_img);

                            let (logical_w, logical_h) = match stretch {
                                Some((tw, th)) => (tw as f32, th as f32),
                                None => (width as f32 / item_scale, height as f32 / item_scale),
                            };
                            let x0 = (item_x as f32 / logical_sw) * 2.0 - 1.0;
                            let y0 = 1.0 - (item_y as f32 / logical_sh) * 2.0;
                            let x1 = ((item_x as f32 + logical_w) / logical_sw) * 2.0 - 1.0;
                            let y1 = 1.0 - ((item_y as f32 + logical_h) / logical_sh) * 2.0;

                            let verts: [f32; 16] = [
                                x0, y1, 0.0, 1.0,
                                x1, y1, 1.0, 1.0,
                                x0, y0, 0.0, 0.0,
                                x1, y0, 1.0, 0.0,
                            ];

                            let vert_stride = (4 * std::mem::size_of::<f32>()) as i32;
                            gl::EnableVertexAttribArray(0);
                            gl::VertexAttribPointer(0, 2, gl::FLOAT, gl::FALSE, vert_stride, verts.as_ptr() as *const std::ffi::c_void);
                            gl::EnableVertexAttribArray(1);
                            gl::VertexAttribPointer(1, 2, gl::FLOAT, gl::FALSE, vert_stride, verts.as_ptr().add(2) as *const std::ffi::c_void);
                            gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);
                            gl::DisableVertexAttribArray(0);
                            gl::DisableVertexAttribArray(1);
                            gl::DeleteTextures(1, &tex);
                            log::debug!("DmaBuf: EGL imported {}x{}", width, height);
                            continue;
                        }
                        log::warn!("DmaBuf: eglCreateImageKHR failed, trying CPU fallback");
                    }

                    // gfx-present-cpu PRODUCTION path (Termux-parity: raw dmabuf
                    // fd + mmap + texture upload, same class as lorie's 1274
                    // ingress). Reached when EGL import failed or is
                    // unavailable; identical GL calls as before, plus
                    // production serial/frames counters (logs only).
                    let w = width as usize;
                    let h = height as usize;
                    let s = stride as usize;
                    let o = offset as usize;
                    if let Some(pixels) = cpu_read_dmabuf(
                        fd.as_raw_fd(), o, s, w, h,
                    ) {
                        let mut tex: gl::types::GLuint = 0;
                        gl::GenTextures(1, &mut tex);
                        gl::BindTexture(gl::TEXTURE_2D, tex);
                        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as gl::types::GLint);
                        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as gl::types::GLint);
                        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as gl::types::GLint);
                        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as gl::types::GLint);
                        gl::TexImage2D(gl::TEXTURE_2D, 0, gl::RGBA as i32,
                                       width, height, 0, gl::RGBA,
                                       gl::UNSIGNED_BYTE, pixels.as_ptr() as *const std::ffi::c_void);

                        let (logical_w, logical_h) = match stretch {
                            Some((tw, th)) => (tw as f32, th as f32),
                            None => (width as f32 / item_scale, height as f32 / item_scale),
                        };
                        let x0 = (item_x as f32 / logical_sw) * 2.0 - 1.0;
                        let y0 = 1.0 - (item_y as f32 / logical_sh) * 2.0;
                        let x1 = ((item_x as f32 + logical_w) / logical_sw) * 2.0 - 1.0;
                        let y1 = 1.0 - ((item_y as f32 + logical_h) / logical_sh) * 2.0;

                        let verts: [f32; 16] = [
                            x0, y1, 0.0, 1.0,
                            x1, y1, 1.0, 1.0,
                            x0, y0, 0.0, 0.0,
                            x1, y0, 1.0, 0.0,
                        ];

                        let vert_stride = (4 * std::mem::size_of::<f32>()) as i32;
                        gl::EnableVertexAttribArray(0);
                        gl::VertexAttribPointer(0, 2, gl::FLOAT, gl::FALSE, vert_stride, verts.as_ptr() as *const std::ffi::c_void);
                        gl::EnableVertexAttribArray(1);
                        gl::VertexAttribPointer(1, 2, gl::FLOAT, gl::FALSE, vert_stride, verts.as_ptr().add(2) as *const std::ffi::c_void);
                        gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);
                        gl::DisableVertexAttribArray(0);
                        gl::DisableVertexAttribArray(1);
                        gl::DeleteTextures(1, &tex);
                        let (present_serial, present_frames) =
                            crate::android::gfx::gpu_copy::present_cpu_next();
                        log::debug!(
                            "gfx-present-cpu source=cpu_upload serial={} {}x{} stride={}",
                            present_serial, width, height, stride,
                        );
                        if present_frames == 1 || present_frames % 300 == 0 {
                            log::info!(
                                "gfx-present-cpu frames={} last_serial={} {}x{}",
                                present_frames, present_serial, width, height,
                            );
                        }
                        continue;
                    }
                    log::warn!("DmaBuf: fallback failed, skipping");
                    continue;
                }
            }
        }

        gl::UseProgram(0);
        state.current_program = 0;

        // Screencopy readback: default framebuffer holds the final composite
        // here; after the swap its contents go to SurfaceFlinger and are no
        // longer readable. Scoped Vec, moved out by the compositor loop.
        if let Some((cw, ch)) = state.screencopy_armed.take() {
            let n = (cw as usize)
                .saturating_mul(ch as usize)
                .saturating_mul(4);
            if n > 0 && n <= crate::android::backend::wayland::screencopy::MAX_CAPTURE_BYTES {
                let mut px = vec![0u8; n];
                gl::PixelStorei(gl::PACK_ALIGNMENT, 1);
                gl::ReadPixels(
                    0,
                    0,
                    cw,
                    ch,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    px.as_mut_ptr() as *mut std::ffi::c_void,
                );
                state.screencopy_pixels = Some(px);
            } else {
                log::warn!("screencopy readback refused ({} bytes)", n);
            }
        }

        // Speed experiment (TEMPORARY, flag-gated): explicit interval
        // both ways (0 = never block, 1 = default vsync block) so the
        // A/B comparison runs on one build.
        let _ = eglSwapInterval(display, if loop_uncapped() { 0 } else { 1 });
        let swap_ok = eglSwapBuffers(display, surface);
        log::info!("composite_multi: eglSwapBuffers -> {} (egl_error=0x{:x})", swap_ok, eglGetError());
        let _ = eglMakeCurrent(display, egl::NO_SURFACE, egl::NO_SURFACE, egl::NO_CONTEXT);
    }

    state.frames_presented += 1;
    log::info!("composite_multi: done, frames_presented={}", state.frames_presented);
}

pub fn render_background_tick(state: &AndroidSmithayState) {
    if state.frames_presented > 0 {
        return;
    }
    if !crate::android::backend::wayland::engine_timing::is_rendering_active() {
        return;
    }

    let (display, surface, context) = match (state.egl_display, state.egl_surface, state.egl_context) {
        (Some(d), Some(s), Some(c)) => (d, s, c),
        _ => return,
    };
    let (width, height) = state.surface_size;

    unsafe {
        let _ = eglGetError();
        if eglMakeCurrent(display, surface, surface, context) == egl::FALSE {
            return;
        }
        if width > 0 && height > 0 {
            gl::Viewport(0, 0, width, height);
            gl::ClearColor(0.12, 0.12, 0.18, 1.0);
            gl::Clear(gl::COLOR_BUFFER_BIT);
            // Speed experiment (TEMPORARY, flag-gated): same explicit
            // interval as the main path.
            let _ = eglSwapInterval(display, if loop_uncapped() { 0 } else { 1 });
            eglSwapBuffers(display, surface);
        }
    }
}

use khronos_egl as egl;
use libloading::Library;
use nix::sys::memfd::{memfd_create, MFdFlags};
use nix::unistd::ftruncate;
use smithay::backend::allocator::Format;
use std::ffi::CString;
use std::os::fd::{AsRawFd, OwnedFd};
use libc;

const EGL_NONE: i32 = 0x3038;
const EGL_EXTENSIONS: i32 = 0x3055;
const EGL_LINUX_DMA_BUF_EXT: i32 = 0x3270;
const EGL_LINUX_DRM_FOURCC_EXT: i32 = 0x3271;
const EGL_DMA_BUF_PLANE0_FD_EXT: i32 = 0x3272;
const EGL_DMA_BUF_PLANE0_OFFSET_EXT: i32 = 0x3273;
const EGL_DMA_BUF_PLANE0_PITCH_EXT: i32 = 0x3274;
const EGL_IMAGE_PRESERVED_KHR: i32 = 0x30D2;
const EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT: i32 = 0x3444;
const EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT: i32 = 0x3445;

type EglCreateImageKHR = unsafe extern "C" fn(egl::EGLDisplay, egl::EGLContext, i32, *mut std::ffi::c_void, *const i32) -> *mut std::ffi::c_void;
type EglDestroyImageKHR = unsafe extern "C" fn(egl::EGLDisplay, *mut std::ffi::c_void) -> i32;

#[link(name = "EGL")]
#[allow(dead_code)]
extern "C" {
    fn eglGetDisplay(display_id: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn eglInitialize(display: *mut std::ffi::c_void, major: *mut i32, minor: *mut i32) -> u32;
    fn eglChooseConfig(display: *mut std::ffi::c_void, attrib_list: *const i32, configs: *mut *mut std::ffi::c_void, config_size: i32, num_config: *mut i32) -> u32;
    fn eglCreateWindowSurface(display: *mut std::ffi::c_void, config: *mut std::ffi::c_void, win: *mut std::ffi::c_void, attrib_list: *const i32) -> *mut std::ffi::c_void;
    fn eglCreateContext(display: *mut std::ffi::c_void, config: *mut std::ffi::c_void, share_context: *mut std::ffi::c_void, attrib_list: *const i32) -> *mut std::ffi::c_void;
    fn eglMakeCurrent(display: *mut std::ffi::c_void, draw: *mut std::ffi::c_void, read: *mut std::ffi::c_void, ctx: *mut std::ffi::c_void) -> u32;
    fn eglSwapBuffers(display: *mut std::ffi::c_void, surface: *mut std::ffi::c_void) -> u32;
    fn eglDestroySurface(display: *mut std::ffi::c_void, surface: *mut std::ffi::c_void) -> u32;
    fn eglDestroyContext(display: *mut std::ffi::c_void, ctx: *mut std::ffi::c_void) -> u32;
    fn eglTerminate(display: *mut std::ffi::c_void) -> u32;
    fn eglGetError() -> i32;
    fn eglGetConfigAttrib(display: *mut std::ffi::c_void, config: *mut std::ffi::c_void, attribute: i32, value: *mut i32) -> u32;
    fn eglQuerySurface(display: *mut std::ffi::c_void, surface: *mut std::ffi::c_void, attribute: i32, value: *mut i32) -> u32;
    fn eglGetProcAddress(procname: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    fn eglSwapInterval(display: *mut std::ffi::c_void, interval: i32) -> u32;
    fn eglQueryString(display: *mut std::ffi::c_void, name: i32) -> *const std::ffi::c_char;
}

#[derive(Debug)]
pub struct ShmRegion {
    fd: OwnedFd,
    pub size: usize,
}

impl ShmRegion {
    pub fn fd(&self) -> i32 {
        self.fd.as_raw_fd()
    }
}

#[derive(Debug)]
pub struct AndroidSmithayState {
    pub native_window: Option<*mut ndk_sys::ANativeWindow>,
    pub egl_display: Option<egl::EGLDisplay>,
    pub egl_surface: Option<egl::EGLSurface>,
    pub egl_context: Option<egl::EGLContext>,
    pub egl_config: Option<egl::EGLConfig>,
    pub egl_lib: Option<Library>,
    pub gl_program: Option<u32>,
    pub gl_cursor_program: Option<u32>,
    /// Last bound GL program / blend state (P0: skip redundant
    /// UseProgram/Enable calls; GL defaults are 0/false).
    pub current_program: u32,
    pub current_blend: bool,
    pub surface_size: (i32, i32),
    /// Safe-area offsets: status bar / camera notch insets in pixels.
    /// Touch coordinates must be offset by these before routing.
    pub x_offset: i32,
    pub y_offset: i32,
    pub physical_size_mm: (i32, i32),
    pub scroll_sensitivity: f32,
    pub refresh_rate: f32,
    pub shm_enabled: bool,
    pub shm_region: Option<ShmRegion>,
    pub frames_presented: u64,
    /// Real dmabuf formats from eglQueryDmaBufFormats/ModifiersEXT
    /// (empty = unqueried or unsupported). Diagnostic today; feeds
    /// dmabuf feedback advertisement next.
    pub dmabuf_formats: Vec<Format>,
    /// Screencopy readback: armed size (w,h) = read WxH RGBA pixels just
    /// before eglSwapBuffers into `screencopy_pixels`. Armed/cleared by the
    /// compositor loop; transient per capture, never retained.
    pub screencopy_armed: Option<(i32, i32)>,
    pub screencopy_pixels: Option<Vec<u8>>,
    /// User-requested resolution override (set by SetResolution from Dashboard).
    /// When Some, SurfaceChanged uses this instead of native Android dimensions.
    pub requested_resolution: Option<(i32, i32)>,
    /// User-requested scale override (set by SetScale from Dashboard).
    /// When Some, SurfaceChanged re-applies this after surface recreation.
    pub requested_scale: Option<f32>,
    /// Current output scale for NDC coordinate conversion.
    /// Updated whenever scale changes (from Dashboard or surface recreation).
    pub current_scale: f32,
    /// Whether EGL_EXT_image_dma_buf_import is available on this device
    pub has_dmabuf_import: bool,
    /// Whether EGL_EXT_image_dma_buf_import_modifiers is available on this device
    pub has_dmabuf_import_modifiers: bool,
    /// EGL_EXT_image_dma_buf_import function pointers
    pub egl_create_image_khr: Option<EglCreateImageKHR>,
    pub egl_destroy_image_khr: Option<EglDestroyImageKHR>,
    /// GL_OES_EGL_image function pointer
    pub gl_egl_image_target_texture_2d_oes: Option<unsafe extern "C" fn(gl::types::GLenum, *mut std::ffi::c_void)>,
    /// Fragment shader for DMA-BUF textures (no BGR swap)
    pub gl_dmabuf_program: Option<u32>,
    pub gl_cursor_dmabuf_program: Option<u32>,
    /// Last physical size applied to the native EGL window surface.
    /// Compared to skip redundant recreations.
    pub native_window_size: (i32, i32),
    /// Failed resize attempts per requested size. After MAX_RESIZE_ATTEMPTS
    /// the size is accepted as-is (logged once) so a persistently failing
    /// recreate can never storm or freeze rendering.
    pub resize_attempts: std::collections::HashMap<(i32, i32), u8>,
    /// SHM texture cache: key ((surface id << 32) | commit seq) ->
    /// (texture, width, height). Static windows skip CPU copy (producer
    /// sends empty pixels) AND GPU re-upload (cache hit) on every
    /// re-render; only committed surfaces re-upload. Bounded by one entry
    /// per live surface (superseded keys evicted on insert, dead surfaces
    /// evicted via lossless EvictTexture queue) — no cap, so no
    /// refusal desync is possible.
    pub tex_cache: std::collections::HashMap<u64, (gl::types::GLuint, i32, i32)>,
    /// surface id -> currently cached key (for supersede eviction).
    pub tex_surface_key: std::collections::HashMap<u32, u64>,
    /// Freeze triage (TEMPORARY): upload census per surface id, so logcat
    /// proves whether fresh pixels arrive during a freeze. Bounded by live
    /// surfaces like tex_surface_key.
    pub upl_diag: std::collections::HashMap<u32, u64>,
    /// Speed triage (TEMPORARY, Phase 1): CPU copy vs GL upload
    /// nanoseconds per surface (cumulative + count; averaged in UplDiag).
    pub upl_cpu_ns: std::collections::HashMap<u32, (u64, u64)>,
    pub upl_gl_ns: std::collections::HashMap<u32, (u64, u64)>,
}

impl AndroidSmithayState {
    pub fn new() -> Self {
        Self {
            native_window: None,
            egl_display: None,
            egl_surface: None,
            egl_context: None,
            egl_config: None,
            egl_lib: None,
            gl_program: None,
            gl_cursor_program: None,
            current_program: 0,
            current_blend: false,
            surface_size: (0, 0),
            x_offset: 0,
            y_offset: 0,
            physical_size_mm: (155, 87),
            scroll_sensitivity: 1.0,
            refresh_rate: 60.0,
            shm_enabled: false,
            shm_region: None,
            frames_presented: 0,
            dmabuf_formats: Vec::new(),
            screencopy_armed: None,
            screencopy_pixels: None,
            requested_resolution: None,
            requested_scale: None,
            current_scale: 1.0,
            has_dmabuf_import: false,
            has_dmabuf_import_modifiers: false,
            egl_create_image_khr: None,
            egl_destroy_image_khr: None,
            gl_egl_image_target_texture_2d_oes: None,
            gl_dmabuf_program: None,
            gl_cursor_dmabuf_program: None,
            native_window_size: (0, 0),
            resize_attempts: std::collections::HashMap::new(),
            tex_cache: std::collections::HashMap::new(),
            tex_surface_key: std::collections::HashMap::new(),
            upl_diag: std::collections::HashMap::new(),
            upl_cpu_ns: std::collections::HashMap::new(),
            upl_gl_ns: std::collections::HashMap::new(),
        }
    }
}

// SAFETY: The state is owned by the compositor thread (single-thread access).
unsafe impl Send for AndroidSmithayState {}

pub(crate) enum RenderItem {
    Shm {
        pixels: Vec<u8>,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        scale: f32,
        is_cursor: bool,
        /// True when the source buffer carries no meaningful alpha
        /// (e.g. XRGB): drawn opaque with blending off (old path).
        /// ARGB surfaces (menus, shadows, rounded corners) set this false
        /// so translucency blends instead of rendering black.
        opaque: bool,
        /// Texture-cache key ((surface id << 32) | commit seq), or 0 to
        /// bypass caching. On a cache hit the producer sends EMPTY pixels
        /// (no CPU copy) and the texture is rebound without re-upload.
        cache: u64,
        /// Optional stretch target (logical quad size). When Some, the
        /// buffer is sampled to fill this quad instead of its natural
        /// buffer/scale size — used for layer surfaces whose arranged
        /// geometry is newer than their committed buffer (post-swap
        /// transition). None = natural size.
        stretch: Option<(i32, i32)>,
        /// P0 damage sub-update: (x, y, w, h) in BUFFER pixels. When Some,
        /// `pixels` holds ONLY those contiguous box rows (not the full
        /// frame) for one glTexSubImage2D against the live texture. None
        /// = full-frame pixels for glTexImage2D (or empty for rebind).
        damage: Option<(i32, i32, i32, i32)>,
    },
    DmaBuf {
        fd: OwnedFd,
        fourcc: u32,
        modifier: u64,
        offset: u32,
        stride: u32,
        width: i32,
        height: i32,
        x: i32,
        y: i32,
        scale: f32,
        is_cursor: bool,
        /// Stretch target (logical quad), same semantics as Shm.stretch.
        stretch: Option<(i32, i32)>,
    },
    /// Drop one cached texture by surface id (sent on surface destroy).
    EvictTexture(u32),
}

impl RenderItem {
    pub fn is_cursor(&self) -> bool {
        match self {
            RenderItem::Shm { is_cursor, .. } => *is_cursor,
            RenderItem::DmaBuf { is_cursor, .. } => *is_cursor,
            RenderItem::EvictTexture(_) => false,
        }
    }
}

/// Drain the render-item channel and composite everything.
/// The compositor thread owns the receiver; the Wayland thread sends
/// items via its sender (stored on `AndroidSeatRuntime`).
/// Speed experiment (TEMPORARY, flag-gated): uncapped compositor loop.
/// OFF by default. When the app-private flag file exists (or env
/// WINLAND_UNCAPPED_LOOP=1), eglSwapBuffers never blocks AND the runtime
/// loop sleep drops the display-rate cap (2ms floor stays). Renders still
/// happen only on commits/commands/heartbeat (gate untouched): no useless
/// renders. Both branches applied explicitly every frame so toggling the
/// file flips behavior at runtime with no reinstall.
pub(crate) fn loop_uncapped() -> bool {
    std::env::var("WINLAND_UNCAPPED_LOOP").as_deref() == Ok("1")
        || std::path::Path::new(
            "/data/data/com.winland.server/files/tmp/WINLAND_UNCAPPED_LOOP",
        )
        .exists()
}

/// Speed experiment (TEMPORARY): adaptive-gate holdover, runtime-tunable
/// with no rebuild. File WINLAND_UNCAPPED_HOLDOVER_MS containing
/// milliseconds (clamped 10..1000, default 100). Per-spin file read is
/// ~µs against an ms budget; compare values (e.g. 50 vs 200) before any
/// default-on decision.
pub(crate) fn uncap_holdover() -> std::time::Duration {
    const DEF_MS: u64 = 100;
    let ms = std::fs::read_to_string(
        "/data/data/com.winland.server/files/tmp/WINLAND_UNCAPPED_HOLDOVER_MS",
    )
    .ok()
    .and_then(|s| s.trim().parse::<u64>().ok())
    .filter(|&v| (10..=1000).contains(&v))
    .unwrap_or(DEF_MS);
    std::time::Duration::from_millis(ms)
}
pub fn flush_deferred_composite(
    state: &mut AndroidSmithayState,
    rx: &crossbeam_channel::Receiver<Vec<RenderItem>>,
) {
    // (T2d) Never consume frames the GL thread cannot composite: a
    // drained-but-dropped frame (egl surface torn down across
    // suspend/resume) leaves compositor-side keys marked SENT while GL
    // holds nothing — every later frame then hits the silent
    // rebind-miss skip forever (proven by post-resume `not ready`
    // warns + permanently invisible static surfaces). Keep them queued
    // until the surface is back; the bounded channel + send-side
    // evict-restore keep keys dirty, so the first valid frame re-sends
    // full pixels (self-healing). Queue depth is visible via the
    // RenderSend dropped-lines if a slow resume ever piles up.
    if state.egl_display.is_none() || state.egl_surface.is_none() || state.egl_context.is_none() {
        // Rate-limited: this path spins hot while EGL is down; one line per
        // 2s keeps diagnostics readable (unlimited spam buries real logs and
        // burns battery). Rendering still retries every spin.
        static LAST_DEFERRED_LOG_MS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if now.saturating_sub(LAST_DEFERRED_LOG_MS.load(std::sync::atomic::Ordering::Relaxed)) > 2000
        {
            LAST_DEFERRED_LOG_MS.store(now, std::sync::atomic::Ordering::Relaxed);
            log::debug!("flush: deferred (egl not ready), keeping {} queued", rx.len());
        }
        return;
    }
    let mut all_items: Vec<RenderItem> = Vec::new();
    while let Ok(items) = rx.try_recv() {
        all_items.extend(items);
    }
    // Re-read the published output scale on EVERY flush, even with no
    // items: a guest-driven scale change (wlr-output-management) whose
    // clients have not recommitted yet must still move the viewport
    // immediately, or the scene keeps rendering at the stale scale.
    state.current_scale = crate::android::command_channel::get_scale().max(0.1);
    if !all_items.is_empty() {
        composite_multi(state, &all_items);
    }
}

/// Lightweight suspend: destroy only the EGL surface + ANativeWindow.
/// Keep the EGL context, display, shaders, and textures alive so Wayland
/// clients continue rendering headless. On resume, only a new surface is created.
pub fn suspend_native_window_inner(state: &mut AndroidSmithayState) {
    if let Some(display) = state.egl_display {
        unsafe {
            let _ = eglMakeCurrent(display, egl::NO_SURFACE, egl::NO_SURFACE, egl::NO_CONTEXT);
            if let Some(surface) = state.egl_surface.take() {
                let _ = eglDestroySurface(display, surface);
            }
        }
        log::info!("EGL: Surface suspended (context kept alive)");
    }
    state.egl_surface = None;

    if let Some(ptr) = state.native_window.take() {
        unsafe {
            ndk_sys::ANativeWindow_release(ptr);
        }
        log::info!("Android backend: ANativeWindow released (context kept alive)");
    }
}

pub fn suspend_native_window(state: &mut AndroidSmithayState) {
    suspend_native_window_inner(state);
}

/// Max recreate attempts per requested size before accepting it as-is.
/// Without a cap, a persistently failing recreate (bad driver state)
/// would destroy+fail on every size event: flicker, log spam, and if the
/// rollback also fails, permanently skipped frames (freeze look).
const MAX_RESIZE_ATTEMPTS: u8 = 3;

/// Query the granted size of an EGL window surface. None on query failure.
fn query_egl_size(display: egl::EGLDisplay, surface: egl::EGLSurface) -> Option<(i32, i32)> {
    // EGL_WIDTH=0x3057, EGL_HEIGHT=0x3056, EGL_TRUE=1.
    unsafe {
        let mut w: i32 = -1;
        let mut h: i32 = -1;
        if eglQuerySurface(display, surface, 0x3057, &mut w) != 1 {
            return None;
        }
        if eglQuerySurface(display, surface, 0x3056, &mut h) != 1 {
            return None;
        }
        Some((w, h))
    }
}

/// Recreate the EGL window surface when the physical viewport size really
/// changed (rotation / resolution / scale-with-size). The EGL surface fixes
/// its buffer geometry at creation time: without this, glViewport + logical
/// state update correctly but swaps present new viewports into OLD buffers
/// (wrapped/clipped scene that only a full restart heals).
/// Safety design (storm/freeze proof):
/// - Verify FIRST: if the live surface already grants the requested size,
///   just sync tracking, no destroy (covers drivers where auto-size works).
/// - Only display/context/config/surface all live proceed to destroy.
/// - On create failure: roll back to a surface of the OLD size immediately,
///   so rendering never strands on None from our own resize.
/// - Attempts per size capped (MAX_RESIZE_ATTEMPTS); beyond that the size
///   is accepted with one error log and never retried.
/// Only the SURFACE is destroyed/recreated — display, context, config,
/// programs and textures (incl. the SHM texture cache) survive untouched.
/// Recreate the EGL window surface at the requested size.
/// Returns true when the live surface grants exactly (width,height) — or
/// when no work was needed (no-op / pre-bind / suspended). Returns false
/// when recreation failed or rolled back to the old size (G-1): the caller
/// must then re-broadcast the ACTUAL state so Wayland clients re-read and
/// correct instead of displaying a lie.
pub fn resize_native_surface(state: &mut AndroidSmithayState, width: i32, height: i32) -> bool {
    if width <= 0 || height <= 0 {
        return false;
    }
    if state.native_window_size == (width, height) {
        return true;
    }
    let (Some(display), Some(context), Some(config), Some(old_surface)) = (
        state.egl_display,
        state.egl_context,
        state.egl_config,
        state.egl_surface,
    ) else {
        return true;
    };
    let Some(ptr) = state.native_window else {
        return true;
    };
    // Verify-first: maybe the surface already grants it (auto-size drivers).
    if let Some((gw, gh)) = query_egl_size(display, old_surface) {
        if (gw, gh) == (width, height) {
            state.native_window_size = (width, height);
            state.resize_attempts.remove(&(width, height));
            return true;
        }
    }
    // Attempt cap: never storm a persistently failing size.
    let attempts = state.resize_attempts.get(&(width, height)).copied().unwrap_or(0);
    if attempts >= MAX_RESIZE_ATTEMPTS {
        return false;
    }
    state
        .resize_attempts
        .insert((width, height), attempts + 1);
    let old_size = state.native_window_size;
    log::info!(
        "EGL: resize_native_surface requested={}x{} tracked={}x{} (attempt {})",
        width, height, old_size.0, old_size.1, attempts + 1
    );
    unsafe {
        ndk_sys::ANativeWindow_setBuffersGeometry(ptr, width, height, 2);
        let _ = eglMakeCurrent(display, egl::NO_SURFACE, egl::NO_SURFACE, egl::NO_CONTEXT);
        let _ = eglDestroySurface(display, old_surface);
        state.egl_surface = None;
        // Try requested size first, then roll back to the old size so a
        // failed resize never strands rendering on None.
        for (rw, rh, is_retry) in [(width, height, false), (old_size.0, old_size.1, true)] {
            if rw <= 0 || rh <= 0 {
                continue;
            }
            if is_retry {
                ndk_sys::ANativeWindow_setBuffersGeometry(ptr, rw, rh, 2);
            }
            let mut inner_attempts = 0;
            loop {
                let surface = eglCreateWindowSurface(
                    display,
                    config,
                    ptr as *mut _,
                    std::ptr::null(),
                );
                if surface != egl::NO_SURFACE {
                    state.egl_surface = Some(surface);
                    state.native_window_size = (rw, rh);
                    let _ = eglMakeCurrent(display, surface, surface, context);
                    if !is_retry {
                        state.resize_attempts.remove(&(width, height));
                    }
                    log::info!(
                        "EGL: window surface recreated at {}x{}{} (context/textures kept)",
                        rw,
                        rh,
                        if is_retry { " [rollback]" } else { "" }
                    );
                    // Rollback grants the OLD size, not the requested one.
                    return !is_retry;
                }
                let err = eglGetError();
                if err == 0x3003 && inner_attempts < 3 {
                    inner_attempts += 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    continue;
                }
                log::error!(
                    "EGL: surface recreation failed 0x{:x} at {}x{}",
                    err, rw, rh
                );
                break;
            }
        }
        log::error!(
            "EGL: resize to {}x{} failed (rollback exhausted); frames skip until next size event",
            width, height
        );
        false
    }
}

/// Full teardown: destroys EGL context, display, shaders, surface, and window.
/// Only used during final compositor shutdown (not for suspend/resume).
fn release_native_window_inner(state: &mut AndroidSmithayState) {
    if let Some(display) = state.egl_display {
        unsafe {
            let _ = eglMakeCurrent(display, egl::NO_SURFACE, egl::NO_SURFACE, egl::NO_CONTEXT);

            if let Some(prog) = state.gl_program {
                gl::DeleteProgram(prog);
                state.gl_program = None;
            }
            if let Some(prog) = state.gl_cursor_program {
                gl::DeleteProgram(prog);
                state.gl_cursor_program = None;
            }
            if let Some(prog) = state.gl_dmabuf_program {
                gl::DeleteProgram(prog);
                state.gl_dmabuf_program = None;
            }
            if let Some(prog) = state.gl_cursor_dmabuf_program {
                gl::DeleteProgram(prog);
                state.gl_cursor_dmabuf_program = None;
            }

            if let Some(surface) = state.egl_surface.take() {
                let _ = eglDestroySurface(display, surface);
            }
            if let Some(context) = state.egl_context.take() {
                let _ = eglDestroyContext(display, context);
            }
        }
        log::info!("EGL: Surface and Context destroyed");
    }

    state.egl_display = None;
    state.egl_surface = None;
    state.egl_context = None;
    state.egl_config = None;
    state.egl_lib = None;

    if let Some(ptr) = state.native_window.take() {
        unsafe {
            ndk_sys::ANativeWindow_release(ptr);
        }
        log::info!("Android backend: ANativeWindow released");
    }
}

/// Initialize or re-initialize EGL on the compositor thread.
/// Fast-path: if EGL context already exists, only create a new surface + make current.
/// Full init: first-time setup of display, config, context, shaders.
pub fn bind_native_window(state: &mut AndroidSmithayState, native_window_ptr: *mut ndk_sys::ANativeWindow) -> Result<(), String> {
    if native_window_ptr.is_null() {
        return Err("ANativeWindow pointer is null".to_string());
    }

    // ── Fast-path: context already alive, just create a new surface ──
    if let (Some(display), Some(context), Some(config)) = (state.egl_display, state.egl_context, state.egl_config) {
        // Destroy old surface if any (from a previous suspend)
        if state.egl_surface.is_some() {
            unsafe { let _ = eglDestroySurface(display, state.egl_surface.take().unwrap()); }
        }
        if let Some(old_window) = state.native_window.take() {
            unsafe { ndk_sys::ANativeWindow_release(old_window); }
        }

        unsafe { ndk_sys::ANativeWindow_acquire(native_window_ptr); }

        unsafe { ndk_sys::ANativeWindow_setBuffersGeometry(native_window_ptr, 0, 0, 2); }

        let mut attempts = 0;
        loop {
            let surface = unsafe { eglCreateWindowSurface(display, config, native_window_ptr as *mut _, std::ptr::null()) };
            if surface != egl::NO_SURFACE {
                state.egl_surface = Some(surface);
                state.native_window = Some(native_window_ptr);
                unsafe { let _ = eglMakeCurrent(display, surface, surface, context); }
                unsafe { let _ = eglMakeCurrent(display, egl::NO_SURFACE, egl::NO_SURFACE, egl::NO_CONTEXT); }
                log::info!("Android backend: ANativeWindow rebound (context reused)");
                return Ok(());
            }
            let err = unsafe { eglGetError() };
            if err == 0x3003 && attempts < 3 {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
                continue;
            }
            return Err(format!("EGL: CreateWindowSurface rebind failed 0x{:x}", err));
        }
    }

    // ── Full init path (first-time setup) ──
    release_native_window_inner(state);

    unsafe {
        ndk_sys::ANativeWindow_acquire(native_window_ptr);
    }

    let egl_lib = unsafe { Library::new("libEGL.so") }.map_err(|e| format!("Failed to load libEGL.so: {e}"))?;

    let display = unsafe { eglGetDisplay(std::ptr::null_mut()) };
    if display == egl::NO_DISPLAY {
        return Err("EGL: GetDisplay failed".to_string());
    }

    let mut major = 0;
    let mut minor = 0;
    if unsafe { eglInitialize(display, &mut major, &mut minor) } == egl::FALSE {
        return Err("EGL: Initialize failed".to_string());
    }
    log::info!("EGL: Initialized version {}.{}", major, minor);

    let egl_extensions = unsafe {
        let ptr = eglQueryString(display, EGL_EXTENSIONS);
        if ptr.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(ptr).to_string_lossy().to_string()
        }
    };
    let has_dmabuf = egl_extensions.contains("EGL_EXT_image_dma_buf_import");
    let has_dmabuf_mods = egl_extensions.contains("EGL_EXT_image_dma_buf_import_modifiers");
    let has_native_buffer = egl_extensions.contains("EGL_ANDROID_image_native_buffer");
    let has_get_client_buffer_ext =
        egl_extensions.contains("EGL_ANDROID_get_native_client_buffer");
    // Read-only proc availability (no calls): mirrors the loaders below.
    let proc_ok = |name: &str| -> bool {
        let c = match std::ffi::CString::new(name) {
            Ok(c) => c,
            Err(_) => return false,
        };
        !unsafe { eglGetProcAddress(c.as_ptr()) }.is_null()
    };
    log::info!("EGL gfx-caps: has_dmabuf_import={} has_dmabuf_modifiers={} native_buffer={} get_client_buffer_ext={} procs(create/destroy/target_tex2d/get_client_buffer)={}/{}/{}/{}",
               has_dmabuf, has_dmabuf_mods, has_native_buffer, has_get_client_buffer_ext,
               proc_ok("eglCreateImageKHR"), proc_ok("eglDestroyImageKHR"),
               proc_ok("glEGLImageTargetTexture2DOES"), proc_ok("eglGetNativeClientBufferANDROID"));
    // Full extension string, split at a space boundary into two same-tag
    // lines (logcat truncates ~4KB lines; the tail holds the dmabuf entries).
    {
        let mid = egl_extensions.len() / 2;
        let split_at = egl_extensions[mid..]
            .find(' ')
            .map(|i| mid + i)
            .unwrap_or(egl_extensions.len());
        log::info!("EGL gfx-caps ext[0]: {}", &egl_extensions[..split_at]);
        log::info!("EGL gfx-caps ext[1]: {}", &egl_extensions[split_at..]);
    }
    state.has_dmabuf_import = has_dmabuf;
    state.has_dmabuf_import_modifiers = has_dmabuf_mods;

    // Load EGL extension function pointers for DMA-BUF import
    if has_dmabuf {
        unsafe {
            let create_name = std::ffi::CString::new("eglCreateImageKHR").unwrap();
            let create_ptr = eglGetProcAddress(create_name.as_ptr());
            if !create_ptr.is_null() {
                state.egl_create_image_khr = Some(std::mem::transmute::<_, EglCreateImageKHR>(create_ptr));
            }
            let destroy_name = std::ffi::CString::new("eglDestroyImageKHR").unwrap();
            let destroy_ptr = eglGetProcAddress(destroy_name.as_ptr());
            if !destroy_ptr.is_null() {
                state.egl_destroy_image_khr = Some(std::mem::transmute::<_, EglDestroyImageKHR>(destroy_ptr));
            }
        }
    }

    // Load GL_OES_EGL_image extension
    {
        let name = std::ffi::CString::new("glEGLImageTargetTexture2DOES").unwrap();
        let ptr = unsafe { eglGetProcAddress(name.as_ptr()) };
        if !ptr.is_null() {
            state.gl_egl_image_target_texture_2d_oes = Some(
                unsafe { std::mem::transmute::<_, unsafe extern "C" fn(gl::types::GLenum, *mut std::ffi::c_void)>(ptr) }
            );
        }
    }

    unsafe {
        ndk_sys::ANativeWindow_setBuffersGeometry(native_window_ptr, 0, 0, 2);
    }

    let mut config: egl::EGLConfig = std::ptr::null_mut();
    let mut num_config = 0;
    let config_attempts = [
        [
            egl::RED_SIZE, 8, egl::GREEN_SIZE, 8, egl::BLUE_SIZE, 8, egl::ALPHA_SIZE, 0,
            egl::SURFACE_TYPE, egl::WINDOW_BIT, egl::NONE,
        ],
        [
            egl::RED_SIZE, 8, egl::GREEN_SIZE, 8, egl::BLUE_SIZE, 8, egl::ALPHA_SIZE, 8,
            egl::SURFACE_TYPE, egl::WINDOW_BIT, egl::NONE,
        ],
        [
            egl::RED_SIZE, 5, egl::GREEN_SIZE, 6, egl::BLUE_SIZE, 5, egl::ALPHA_SIZE, 0,
            egl::SURFACE_TYPE, egl::WINDOW_BIT, egl::NONE,
        ],
    ];

    let mut found_config = false;
    for (i, attempt) in config_attempts.iter().enumerate() {
        if unsafe { eglChooseConfig(display, attempt.as_ptr(), &mut config, 1, &mut num_config) } != egl::FALSE && num_config > 0 {
            log::info!("EGL: Successfully selected configuration priority {}", i + 1);
            found_config = true;
            break;
        }
    }

    if !found_config {
        return Err("EGL: ChooseConfig failed".to_string());
    }

    let mut surface = egl::NO_SURFACE;
    let mut attempts = 0;
    const MAX_ATTEMPTS: i32 = 3;

    while attempts < MAX_ATTEMPTS {
        surface = unsafe { eglCreateWindowSurface(display, config, native_window_ptr as *mut _, std::ptr::null()) };
        if surface != egl::NO_SURFACE {
            break;
        }
        let err = unsafe { eglGetError() };
        if err == 0x3003 {
            log::warn!("EGL: CreateWindowSurface busy (0x3003), retrying... (attempt {}/{})", attempts + 1, MAX_ATTEMPTS);
            std::thread::sleep(std::time::Duration::from_millis(100));
            attempts += 1;
        } else {
            return Err(format!("EGL: CreateWindowSurface failed with fatal error 0x{:x}", err));
        }
    }

    if surface == egl::NO_SURFACE {
        return Err(format!("EGL: CreateWindowSurface failed after {} attempts", MAX_ATTEMPTS));
    }

    let ctx_attribs = [egl::CONTEXT_CLIENT_VERSION, 2, egl::NONE];
    let context = unsafe { eglCreateContext(display, config, egl::NO_CONTEXT, ctx_attribs.as_ptr()) };
    if context == egl::NO_CONTEXT {
        return Err("EGL: CreateContext failed".to_string());
    }

    if unsafe { eglMakeCurrent(display, surface, surface, context) } == egl::FALSE {
        return Err("EGL: MakeCurrent failed".to_string());
    }

    gl::load_with(|s| {
        let name = std::ffi::CString::new(s).expect("Failed to create CString for eglGetProcAddress");
        unsafe { eglGetProcAddress(name.as_ptr() as *const _) as *const _ }
    });

    if state.gl_program.is_none() {
        let vs_src = "attribute vec2 aPos; attribute vec2 aTex; varying vec2 vTex; void main(){ vTex=aTex; gl_Position=vec4(aPos,0.0,1.0); }";
        let fs_src = "precision mediump float; varying vec2 vTex; uniform sampler2D uTex; void main(){ vec4 c=texture2D(uTex,vTex); gl_FragColor=vec4(c.b,c.g,c.r,1.0); }";
        let fs_cursor_src = "precision mediump float; varying vec2 vTex; uniform sampler2D uTex; void main(){ vec4 c=texture2D(uTex,vTex); gl_FragColor=vec4(c.b,c.g,c.r,c.a); }";

        // DMA-BUF textures are already in R,G,B,A order from EGL import (no BGR swap)
        let fs_dmabuf_src = "precision mediump float; varying vec2 vTex; uniform sampler2D uTex; void main(){ vec4 c=texture2D(uTex,vTex); gl_FragColor=vec4(c.r,c.g,c.b,1.0); }";
        let fs_cursor_dmabuf_src = "precision mediump float; varying vec2 vTex; uniform sampler2D uTex; void main(){ vec4 c=texture2D(uTex,vTex); gl_FragColor=vec4(c.r,c.g,c.b,c.a); }";

        unsafe {
            let vs = gl::CreateShader(gl::VERTEX_SHADER);
            let c_vs = std::ffi::CString::new(vs_src).unwrap();
            gl::ShaderSource(vs, 1, &c_vs.as_ptr(), std::ptr::null());
            gl::CompileShader(vs);

            let fs = gl::CreateShader(gl::FRAGMENT_SHADER);
            let c_fs = std::ffi::CString::new(fs_src).unwrap();
            gl::ShaderSource(fs, 1, &c_fs.as_ptr(), std::ptr::null());
            gl::CompileShader(fs);
            let program = gl::CreateProgram();
            gl::AttachShader(program, vs);
            gl::AttachShader(program, fs);
            gl::BindAttribLocation(program, 0, std::ffi::CString::new("aPos").unwrap().as_ptr());
            gl::BindAttribLocation(program, 1, std::ffi::CString::new("aTex").unwrap().as_ptr());
            gl::LinkProgram(program);
            state.gl_program = Some(program as u32);
            gl::DeleteShader(fs);

            let fs_cursor = gl::CreateShader(gl::FRAGMENT_SHADER);
            let c_fs_cursor = std::ffi::CString::new(fs_cursor_src).unwrap();
            gl::ShaderSource(fs_cursor, 1, &c_fs_cursor.as_ptr(), std::ptr::null());
            gl::CompileShader(fs_cursor);
            let cursor_program = gl::CreateProgram();
            gl::AttachShader(cursor_program, vs);
            gl::AttachShader(cursor_program, fs_cursor);
            gl::BindAttribLocation(cursor_program, 0, std::ffi::CString::new("aPos").unwrap().as_ptr());
            gl::BindAttribLocation(cursor_program, 1, std::ffi::CString::new("aTex").unwrap().as_ptr());
            gl::LinkProgram(cursor_program);
            state.gl_cursor_program = Some(cursor_program as u32);
            gl::DeleteShader(fs_cursor);

            // DMA-BUF shaders (no BGR swap)
            let fs_dmabuf = gl::CreateShader(gl::FRAGMENT_SHADER);
            let c_fs_dmabuf = std::ffi::CString::new(fs_dmabuf_src).unwrap();
            gl::ShaderSource(fs_dmabuf, 1, &c_fs_dmabuf.as_ptr(), std::ptr::null());
            gl::CompileShader(fs_dmabuf);
            let dmabuf_program = gl::CreateProgram();
            gl::AttachShader(dmabuf_program, vs);
            gl::AttachShader(dmabuf_program, fs_dmabuf);
            gl::BindAttribLocation(dmabuf_program, 0, std::ffi::CString::new("aPos").unwrap().as_ptr());
            gl::BindAttribLocation(dmabuf_program, 1, std::ffi::CString::new("aTex").unwrap().as_ptr());
            gl::LinkProgram(dmabuf_program);
            state.gl_dmabuf_program = Some(dmabuf_program as u32);
            gl::DeleteShader(fs_dmabuf);

            let fs_cursor_dmabuf = gl::CreateShader(gl::FRAGMENT_SHADER);
            let c_fs_cursor_dmabuf = std::ffi::CString::new(fs_cursor_dmabuf_src).unwrap();
            gl::ShaderSource(fs_cursor_dmabuf, 1, &c_fs_cursor_dmabuf.as_ptr(), std::ptr::null());
            gl::CompileShader(fs_cursor_dmabuf);
            let cursor_dmabuf_program = gl::CreateProgram();
            gl::AttachShader(cursor_dmabuf_program, vs);
            gl::AttachShader(cursor_dmabuf_program, fs_cursor_dmabuf);
            gl::BindAttribLocation(cursor_dmabuf_program, 0, std::ffi::CString::new("aPos").unwrap().as_ptr());
            gl::BindAttribLocation(cursor_dmabuf_program, 1, std::ffi::CString::new("aTex").unwrap().as_ptr());
            gl::LinkProgram(cursor_dmabuf_program);
            state.gl_cursor_dmabuf_program = Some(cursor_dmabuf_program as u32);
            gl::DeleteShader(fs_cursor_dmabuf);

            gl::DeleteShader(vs);
        }
    }

    unsafe {
        let _ = eglMakeCurrent(display, egl::NO_SURFACE, egl::NO_SURFACE, egl::NO_CONTEXT);
    }

    state.native_window = Some(native_window_ptr);
    state.egl_display = Some(display);
    state.egl_surface = Some(surface);
    state.egl_context = Some(context);
    state.egl_config = Some(config);
    state.egl_lib = Some(egl_lib);
    log::info!("Android backend: ANativeWindow bound and EGL initialized");
    // Driver caps are knowable only now that a display exists.
    enable_dmabuf_on_compositor(state);
    Ok(())
}

pub fn release_native_window(state: &mut AndroidSmithayState) {
    release_native_window_inner(state);
}

/// eglGetProcAddress as a real unsafe extern fn (the extern-block decl
/// above is a safe-fn type and doesn't satisfy query helpers).
unsafe extern "C" fn egl_get_proc_addr(
    name: *const std::ffi::c_char,
) -> *mut std::ffi::c_void {
    unsafe { eglGetProcAddress(name) }
}

/// Query the driver's real dmabuf import formats and store them for
/// diagnostics (and future feedback advertisement). Idempotent: safe to
/// call at EGL bind and from the EnableDmabuf command.
pub fn enable_dmabuf_on_compositor(state: &mut AndroidSmithayState) {
    let Some(display) = state.egl_display else {
        log::warn!("enable_dmabuf: no EGL display yet, deferring");
        return;
    };
    let formats = unsafe {
        match crate::android::backend::wayland::renderer_config::query_egl_dmabuf_formats(
            display,
            egl_get_proc_addr,
        ) {
            Ok(f) => f,
            Err(e) => {
                log::warn!("enable_dmabuf: query failed: {}", e);
                return;
            }
        }
    };
    let list: Vec<String> = formats
        .iter()
        .map(|f| format!("{:?}/{:?}", f.code, f.modifier))
        .collect();
    log::info!("enable_dmabuf: driver reports {} formats: {}", list.len(), list.join(", "));
    state.dmabuf_formats = formats;
}

pub fn enable_shm_on_compositor(state: &mut AndroidSmithayState) {
    state.shm_enabled = true;
    if state.shm_region.is_none() {
        match create_memfd_region(4 * 1024 * 1024) {
            Ok(region) => {
                log::info!("Android backend: allocated SHM memfd fd={} size={}", region.fd(), region.size);
                state.shm_region = Some(region);
            }
            Err(err) => {
                log::error!("Android backend: failed to allocate SHM memfd: {}", err);
            }
        }
    }
}

pub fn create_memfd_region(size: usize) -> Result<ShmRegion, String> {
    if size == 0 {
        return Err("memfd size must be > 0".to_string());
    }

    let name = CString::new("winland-shm").map_err(|e| e.to_string())?;
    let fd = memfd_create(name.as_c_str(), MFdFlags::MFD_CLOEXEC)
        .map_err(|e| format!("memfd_create failed: {e}"))?;

    ftruncate(&fd, size as i64).map_err(|e| format!("ftruncate failed: {e}"))?;

    Ok(ShmRegion { fd, size })
}

#[cfg(feature = "smithay_android")]
pub mod smithay_globals {
    use smithay::reexports::wayland_server::protocol::wl_shm::WlShm;
    use smithay::reexports::wayland_server::{
        protocol::wl_shm_pool::WlShmPool, DisplayHandle, Dispatch, GlobalDispatch,
    };
    use smithay::wayland::buffer::BufferHandler;
    use smithay::wayland::shm::{ShmBufferUserData, ShmHandler, ShmPoolUserData, ShmState};

    // Helper to create wl_shm global backed by Smithay's memfd-based shm implementation.
    pub fn create_shm_global<D>(display: &DisplayHandle) -> ShmState
    where
        D: GlobalDispatch<WlShm, smithay::wayland::GlobalData>
            + Dispatch<WlShm, smithay::wayland::GlobalData>
            + Dispatch<WlShmPool, ShmPoolUserData>
            + Dispatch<smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer, ShmBufferUserData>
            + BufferHandler
            + ShmHandler
            + 'static,
    {
        ShmState::new::<D>(display, [])
    }
}