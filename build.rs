// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

// The GUI (frontend/dist) is embedded at compile time. Vite gives every build new
// file names, so cargo does not always notice a changed GUI; watching the folder
// makes `cargo build` re-embed it whenever `npm run build` has run.
fn main() {
    println!("cargo:rerun-if-changed=frontend/dist");
}
