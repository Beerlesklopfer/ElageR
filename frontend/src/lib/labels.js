// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Units of label printing. The labels themselves are drawn by the server
// (src/domain/render.rs), for the preview as for printing.

export const mm = (dots, dpi) => (dots * 25.4) / dpi;
export const dots = (mm_, dpi) => Math.round((mm_ * dpi) / 25.4);
