//! Winland <-> Portal engine bridge.
//!
//! Linking both rlibs into one cdylib exports both JNI surfaces from a single
//! `libwinland_core.so`:
//!   - `Java_com_winland_server_*` (unchanged, used by our Kotlin app)
//!   - `Java_app_polarbear_*`      (Portal engine entry points, now available)
//!
//! Kotlin does not need to change a single line for this stage. The next stage
//! rewires selected Anland input calls to the Portal equivalents.

use localdesktop as _portal_engine;
use winland_core as _winland_engine;
