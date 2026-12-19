#define NOMINMAX
#include <windows.h>
#include <vector>
#include <algorithm>
#include "../resources/control_ids.h"

namespace {
struct Control { HWND handle; int id; RECT initial; };
thread_local std::vector<Control> controls;
thread_local RECT client{}, minimum{};
thread_local UINT initialDpi = 96, currentDpi = 96;
thread_local int hubOffset = 0;
int scale(int value) { return MulDiv(value, currentDpi, initialDpi); }
}

extern "C" void remember_layout(HWND window) {
  controls.clear();
  initialDpi = currentDpi = std::max(1u, GetDpiForWindow(window));
  hubOffset = 0;
  GetClientRect(window,&client);
  GetWindowRect(window,&minimum);
  for(HWND child=GetWindow(window,GW_CHILD);child;child=GetWindow(child,GW_HWNDNEXT)){
    RECT rect{};
    GetWindowRect(child,&rect);
    MapWindowPoints(nullptr,window,reinterpret_cast<POINT*>(&rect),2);
    controls.push_back({child,GetDlgCtrlID(child),rect});
  }
  RECT units{0,0,104,62};
  MapDialogRect(window,&units);
  SendDlgItemMessageW(window,ID_FRAME_LIST,LB_SETITEMHEIGHT,0,units.bottom);
  SendDlgItemMessageW(window,ID_FRAME_LIST,LB_SETCOLUMNWIDTH,units.right,0);
}
extern "C" void constrain_layout(MINMAXINFO* info){
  if (!controls.empty()) {
    info->ptMinTrackSize.x=scale(minimum.right-minimum.left);
    info->ptMinTrackSize.y=scale(minimum.bottom-minimum.top);
  }
}
extern "C" void resize_layout(HWND window){
  if(controls.empty() || IsIconic(window))return;
  RECT area{};
  GetClientRect(window,&area);
  currentDpi = std::max(1u, GetDpiForWindow(window));
  int dx=std::max(0L,area.right-scale(client.right)), dy=std::max(0L,area.bottom-scale(client.bottom));
  for(const auto& control:controls){
    auto r=control.initial;
    int x=scale(r.left),y=scale(r.top),w=scale(r.right)-x,h=scale(r.bottom)-y;
    if(control.id==ID_FIND || control.id==ID_OVERVIEW){
      y-=scale(hubOffset);
      if(control.id==ID_OVERVIEW) h+=scale(hubOffset);
    }
    switch(control.id){
      case ID_EMPTY_TITLE:case ID_EMPTY_BODY:case ID_GET_STARTED:x+=dx/2;y+=dy/2;break;
      case ID_PROJECT_LIST:h+=dy;break;
      case ID_TAGLINE:case ID_TAGLINE_ZH:case ID_PROJECT_ACTIONS:case ID_STORAGE:case ID_ARCHIVES:y+=dy;break;
      case ID_ACTIVITY:case ID_OVERVIEW:w+=dx;h+=dy;break;
      case ID_HISTORY_TEXT:x+=dx/2;w+=dx-dx/2;h+=dy;break;
      case ID_VERSIONS:x+=dx/2;w+=dx-dx/2;break;
      case ID_LIBRARY:w+=dx/2;h+=dy;break;
      case ID_CAPTURE:case ID_TIMELINE:case ID_WORKSPACE:case ID_RESEARCH:x+=dx/2;break;
      case ID_QUERY:case ID_SEARCH:case ID_CITATION:case ID_FILE_RECORD:case ID_FILTER_SCOPE:case ID_TIMELINE_FILTER:
      case ID_PROFILE:case ID_CAPTURE_NOW:case ID_RECORDING_STATUS:x+=dx;break;
      case ID_DISPLAY_LIST:w+=dx;break;
      case ID_CAPTURE_INTERVAL:case ID_CUSTOM:x+=dx;break;
      case ID_FRAME_LIST:w+=dx/2;h+=dy;break;
      case ID_FRAME_PREVIEW:x+=dx/2;w+=dx-dx/2;h+=dy;break;
      case ID_FIND:case ID_LIBRARY_INFO:case ID_INPUT_SUMMARY:case ID_PROJECT_HEADING:w+=dx;break;
      case ID_FRAME_NOTE:case ID_EXPORT_STATUS:y+=dy;w+=dx;break;
      case ID_SAVE_NOTE:case ID_DELETE_FRAME:case ID_DECLARATION:x+=dx;y+=dy;break;
      case ID_EXPORT:x+=dx;break;
      case ID_TOGGLE_FRAME:case ID_SELECT_ALL_FRAMES:case ID_INVERT:case ID_NONE:
      case ID_DETAIL:case ID_COPY:case ID_RESOURCES:case ID_HISTORY_MORE:y+=dy;break;
      default:break;
    }
    SetWindowPos(control.handle,nullptr,x,y,w,h,SWP_NOACTIVATE|SWP_NOZORDER);
  }
}
extern "C" void set_hub_layout(HWND window, bool hub, bool recording) {
  int next = 0;
  if (hub) {
    int search = 0, action = 0;
    for (const auto& control : controls) {
      if (control.id == ID_FIND) search = control.initial.top;
      if (control.id == (recording ? ID_CAPTURE : ID_START_RECORDING)) action = control.initial.top;
    }
    next = std::max(0, search - action);
  }
  if (next != hubOffset) {
    hubOffset = next;
    resize_layout(window);
  }
}
extern "C" void lock_scope(HWND window,bool active){
  EnableWindow(GetDlgItem(window,ID_DISPLAY_LIST),!active);
}
