#pragma once
#include <windows.h>

// Same field order as theme::NativeColors. Use the UI thread's palette only for
// display. Never recolor user images, PDF pages, screenshots or exported media.
struct EssayColors {
  COLORREF canvas, group, text, added, removed;
};
extern "C" EssayColors essay_native_colors();
extern "C" INT_PTR essay_dialog_theme(HWND, UINT, WPARAM, LPARAM);
