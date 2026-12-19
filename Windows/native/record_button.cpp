#include <windows.h>
#include <commctrl.h>

// The standard push button keeps its text, focus ring and keyboard behavior.
extern "C" void attach_record_icon(HWND button) {
    const int size = MulDiv(16, GetDpiForWindow(button), 96);
    HICON icon = static_cast<HICON>(LoadImageW(GetModuleHandleW(nullptr),
        MAKEINTRESOURCEW(2), IMAGE_ICON, size, size, LR_DEFAULTCOLOR));
    if (!icon) return;
    BUTTON_IMAGELIST images{};
    images.himl = ImageList_Create(size, size, ILC_COLOR32, 1, 0);
    images.margin = {4, 0, 2, 0};
    images.uAlign = BUTTON_IMAGELIST_ALIGN_LEFT;
    if (images.himl && (ImageList_AddIcon(images.himl, icon) < 0 ||
        !Button_SetImageList(button, &images))) {
        ImageList_Destroy(images.himl);
    }
    DestroyIcon(icon);
}

extern "C" void release_record_icon(HWND button) {
    BUTTON_IMAGELIST images{};
    if (Button_GetImageList(button, &images) && images.himl) {
        ImageList_Destroy(images.himl);
    }
}
