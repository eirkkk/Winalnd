# Winland KWin patches for lfdevs 6.6.6 (Ubuntu line)

Appended to the lfdevs quilt series by build-kwin-ubuntu.yml, in filename
order:

- 0019/0020: Portal anland rotation-comeback + clipboard-on-exit fixes.
- 0021: fence only what someone waits for (Portal, ported from anland-6.3.6).
- 0022: send frame callbacks before painting (ported; 6.6 scene API).
- 0023: do not damage pixels next to a surface (ported to the device-space
  paintedDeviceArea API).
- 0026: limit damage rectangles (ported; rects().size() instead of
  rectCount()).

Skipped Portal patches: 0024 (software cursor caching) and 0025
(backgroundcontrast framebuffer fetch) target the 6.3.6 cursor-delegate /
contrast-plugin architecture, which does not exist in KWin 6.6 (cursor is a
scene ImageItem now; the contrast plugin was removed upstream). The generic
Portal gpumanager/QPA patches are likewise N/A here (no gpumanager.cpp in
6.6; lfdevs already ships qpa fallback patches). The Kali 6.7.4 line
(scripts/kali-kwin/patches/) carries the generic patches plus the same
0021/0022/0023/0026 ports.
