// Keep the original private GDI+ session and encoders in one translation unit.
#include "writing_process_native.cpp"
#include "theme.h"
using namespace writing_process;
static thread_local std::string text;
extern "C" {
void draw_rounded_aa(HDC dc, int x, int y, int w, int h, int radius, COLORREF color) {
  if (!GdiplusSession::EnsureStarted() || w <= 0 || h <= 0) return;
  Gdiplus::Graphics g(dc);
  g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
  g.SetPixelOffsetMode(Gdiplus::PixelOffsetModeHalf);
  int d = std::min({radius * 2, w, h});
  Gdiplus::GraphicsPath path;
  if (d <= 0) {
    path.AddRectangle(Gdiplus::Rect(x, y, w, h));
  } else {
    path.AddArc(x, y, d, d, 180.f, 90.f);
    path.AddArc(x + w - d, y, d, d, 270.f, 90.f);
    path.AddArc(x + w - d, y + h - d, d, d, 0.f, 90.f);
    path.AddArc(x, y + h - d, d, d, 90.f, 90.f);
    path.CloseFigure();
  }
  Gdiplus::SolidBrush brush(Gdiplus::Color(255, GetRValue(color), GetGValue(color), GetBValue(color)));
  g.FillPath(&brush, &path);
}
bool draw_circle_aa(HDC dc, int x, int y, int diameter, COLORREF fill, const wchar_t* image_path) {
  if (!GdiplusSession::EnsureStarted() || diameter <= 0) return false;
  Gdiplus::Graphics g(dc);
  g.SetSmoothingMode(Gdiplus::SmoothingModeAntiAlias);
  g.SetInterpolationMode(Gdiplus::InterpolationModeHighQualityBicubic);
  Gdiplus::GraphicsPath clip;
  clip.AddEllipse(x, y, diameter, diameter);
  g.SetClip(&clip);
  Gdiplus::SolidBrush brush(Gdiplus::Color(255, GetRValue(fill), GetGValue(fill), GetBValue(fill)));
  g.FillEllipse(&brush, x, y, diameter, diameter);
  if (image_path && image_path[0]) {
    Gdiplus::Image image(image_path);
    if (image.GetWidth() > 0 && image.GetHeight() > 0) {
      return g.DrawImage(&image, x, y, diameter, diameter) == Gdiplus::Ok;
    }
  }
  return false;
}
const char* monitor(int i, bool name) {
  auto screens=ListDisplays();
  if(i>=screens.size())return nullptr;
  text=name?screens[i].name:screens[i].id; return text.c_str();
}
const char* window_option(int index,bool name) {
  static thread_local std::vector<std::pair<std::string,std::string>> targets;
  if(index==0 && !name) targets=WindowTargets();
  if(index>=targets.size())return nullptr;
  text=name?targets[index].second:targets[index].first;
  return text.c_str();
}
void reset_samples(){last_samples.clear();}
static bool desktop_available(){
  HDESK current=OpenInputDesktop(0,FALSE,DESKTOP_READOBJECTS);
  if(!current)return false;
  wchar_t user[256]{},thread[256]{};
  DWORD size=0;
  bool same=GetUserObjectInformationW(current,UOI_NAME,user,sizeof(user),&size)&&
            GetUserObjectInformationW(GetThreadDesktop(GetCurrentThreadId()),UOI_NAME,thread,sizeof(thread),&size)&&
            _wcsicmp(user,thread)==0;
  CloseDesktop(current);return same;
}
const char* snap(const char* id,const int* region,bool compare,const uint8_t** jpeg,size_t* size){
  static thread_local std::vector<uint8_t> buffer;
  *jpeg=nullptr;*size=0;
  try{
    if(!desktop_available())return "桌面已锁定或切换";
    auto result=CaptureFullScreen(id,region,compare,1920,82);
    if(!result.ok){text=result.error;return text.c_str();}
    if(!desktop_available())return "桌面已锁定或切换";
    buffer=std::move(result.jpeg);*jpeg=buffer.data();*size=buffer.size();
    return nullptr;
  }catch(...){return "无法处理当前画面";}
}
void release_snap(const uint8_t* jpeg,size_t size){
  if(jpeg && size)SecureZeroMemory(const_cast<uint8_t*>(jpeg),size);
}
void telemetry(int mode, int64_t* counts){
  if(mode==1){StartInputTelemetry();return;}
  auto v=mode==2?StopInputTelemetry():TakeInputTelemetryDelta();
  counts[0]=v.key_presses;counts[1]=v.mouse_clicks;
  counts[2]=v.mouse_scrolls;counts[3]=v.mouse_distance_px;
}
const char* foreground(){text=GetForegroundAppName();return text.c_str();}
const char* video(const char* out,const char** paths,const char** titles,int n,int width,double seconds,bool marks){
  VideoEncodeRequest req; req.output_path=out;req.max_width=width;
  req.seconds_per_frame=seconds;req.show_watermark=marks;
  for(int i=0;i<n;i++){req.frame_paths.emplace_back(paths[i]);req.captions.emplace_back(titles[i]);}
  auto result=EncodeTimelapseVideo(req);
  if(result.ok)return nullptr;
  text=result.error;return text.c_str();
}
static bool draw(Gdiplus::Graphics& g,const char* file,int x,int y,int w,int h){
  Gdiplus::Image im(Utf8ToWide(file).c_str());
  if(!im.GetWidth()||!im.GetHeight())return false;
  double s=std::min(double(w)/im.GetWidth(),double(h)/im.GetHeight());
  int a=int(s*im.GetWidth()),b=int(s*im.GetHeight());
  return g.DrawImage(&im,x+(w-a)/2,y+(h-b)/2,a,b)==Gdiplus::Ok;
}
void preview(DRAWITEMSTRUCT* item,const char* file){
  if(!GdiplusSession::EnsureStarted())return;
  const auto paper = essay_native_colors().group;
  Gdiplus::Graphics g(item->hDC);
  g.Clear(Gdiplus::Color(GetRValue(paper), GetGValue(paper), GetBValue(paper)));
  if(file)draw(g,file,0,0,item->rcItem.right,item->rcItem.bottom);
}
bool page(const char* out,bool png,const char* title,const char* summary,const char** paths,const char** labels,int n,int cols,int rows){
  using namespace Gdiplus;
  if(!GdiplusSession::EnsureStarted())return false;
  Bitmap b(1654,2339); Graphics g(&b);g.Clear(Color::White);
  g.SetTextRenderingHint(TextRenderingHintAntiAliasGridFit);
  g.SetInterpolationMode(InterpolationModeHighQualityBicubic);
  SolidBrush ink(Color(23,44,58)),accent(Color(7,107,90));
  Font heading(L"Microsoft YaHei UI",48,FontStyleBold,UnitPixel),body(L"Microsoft YaHei UI",26,FontStyleRegular,UnitPixel);
  auto line=[&](const char* s,Font* f,Brush* c,int x,int y,int w,int h){
    g.DrawString(Utf8ToWide(s).c_str(),-1,f,RectF(float(x),float(y),float(w),float(h)),nullptr,c);
  };
  line(title,&heading,&ink,70,56,1514,79);line(summary,&body,&accent,70,150,1514,216);
  int w=1536/cols,h=1900/rows;
  for(int i=0;i<n;i++){
    int x=70+i%cols*w,y=375+i/cols*h;
    if(!draw(g,paths[i],x,y,w-24,h-136))return false;
    line(labels[i],&body,&ink,x,y+h-126,w-24,118);
  }
  CLSID enc{};
  return GetImageEncoderClsid(png?L"image/png":L"image/jpeg",&enc)&&b.Save(Utf8ToWide(out).c_str(),&enc)==Ok;
}
}

extern "C" const char* choose_file(HWND owner, int mode, const char* suggested) {
  IFileDialog* dialog = nullptr;
  HRESULT hr = CoCreateInstance(mode == 2 ? CLSID_FileSaveDialog : CLSID_FileOpenDialog,
                                nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&dialog));
  if (FAILED(hr)) return nullptr;
  DWORD options = 0;
  dialog->GetOptions(&options);
  dialog->SetOptions(options | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR |
                     (mode == 1 ? FOS_PICKFOLDERS : 0));
  if (mode == 3 || mode == 4) {
    COMDLG_FILTERSPEC types[] = {{L"图片",L"*.png;*.jpg;*.jpeg;*.bmp"}};
    dialog->SetFileTypes(1,types);
    if (mode == 3) {
      IShellItem* pictures=nullptr;
      if(SUCCEEDED(SHGetKnownFolderItem(FOLDERID_PicturesLibrary,KF_FLAG_DEFAULT,nullptr,IID_PPV_ARGS(&pictures)))){
        dialog->SetFolder(pictures);
        pictures->Release();
      }
    }
  }
  if (mode == 2) dialog->SetFileName(Utf8ToWide(suggested).c_str());
  text.clear();
  if (SUCCEEDED(dialog->Show(owner))) {
    IShellItem* item = nullptr;
    if (SUCCEEDED(dialog->GetResult(&item))) {
      PWSTR result = nullptr;
      if (SUCCEEDED(item->GetDisplayName(SIGDN_FILESYSPATH, &result))) {
        text = WideToUtf8(result);
        CoTaskMemFree(result);
      }
      item->Release();
    }
  }
  dialog->Release();
  return text.c_str();
}

extern "C" bool report_page(const char* out, const char* content) {
  using namespace Gdiplus;
  if (!GdiplusSession::EnsureStarted()) return false;
  Bitmap bitmap(1654,2339);
  Graphics g(&bitmap);
  g.Clear(Color::White);
  g.SetTextRenderingHint(TextRenderingHintAntiAliasGridFit);
  Font heading(L"Microsoft YaHei UI",46,FontStyleBold,UnitPixel);
  Font body(L"Microsoft YaHei UI",30,FontStyleRegular,UnitPixel);
  SolidBrush ink(Color(27,41,61));
  g.DrawString(L"创作过程报告",-1,&heading,PointF(90,90),&ink);
  g.DrawString(Utf8ToWide(content).c_str(),-1,&body,RectF(90,200,1474,2060),nullptr,&ink);
  CLSID enc{};
  return GetImageEncoderClsid(L"image/jpeg",&enc) && bitmap.Save(Utf8ToWide(out).c_str(),&enc)==Ok;
}

#include <richedit.h>
namespace {
constexpr auto diffProperty = L"EssayRecording.Diff";
void text_style(HWND view, WPARAM scope, COLORREF color, bool removed=false) {
  CHARFORMAT2W style{};
  style.cbSize=sizeof(style);
  style.dwMask=CFM_COLOR | CFM_STRIKEOUT;
  style.dwEffects=removed ? CFE_STRIKEOUT : 0;
  style.crTextColor=color;
  SendMessageW(view,EM_SETCHARFORMAT,scope,reinterpret_cast<LPARAM>(&style));
}
}

// Keep the current selection and scroll position when the system appearance changes.
extern "C" void refresh_history_colors(HWND view) {
  const auto colors = essay_native_colors();
  SendMessageW(view,EM_SETBKGNDCOLOR,0,colors.group);
  SendMessageW(view,EM_SETMARGINS,EC_LEFTMARGIN|EC_RIGHTMARGIN,MAKELPARAM(10,10));
  CHARRANGE selection{};
  POINT scroll{};
  SendMessageW(view,EM_EXGETSEL,0,reinterpret_cast<LPARAM>(&selection));
  SendMessageW(view,EM_GETSCROLLPOS,0,reinterpret_cast<LPARAM>(&scroll));
  text_style(view,SCF_DEFAULT,colors.text);
  text_style(view,SCF_ALL,colors.text);
  if(GetPropW(view,diffProperty)) {
    // GT_DEFAULT uses one CR per paragraph, matching RichEdit selection offsets.
    // Visual word wrapping must not split a marked paragraph during recoloring.
    const auto length=GetWindowTextLengthW(view);
    std::wstring source(length+1,L'\0');
    GETTEXTEX request{static_cast<DWORD>(source.size()*sizeof(wchar_t)),GT_DEFAULT,1200,nullptr,nullptr};
    const auto count=SendMessageW(view,EM_GETTEXTEX,reinterpret_cast<WPARAM>(&request),
                                  reinterpret_cast<LPARAM>(source.data()));
    source.resize(static_cast<size_t>(std::max<LRESULT>(0,count)));
    for(size_t start=0; start<source.size();) {
      auto end=source.find(L'\r',start);
      if(end==std::wstring::npos)end=source.size();
      const bool removed=source.compare(start,2,L"− ")==0 || source.compare(start,2,L"- ")==0;
      const bool added=source.compare(start,2,L"+ ")==0;
      if(removed || added) {
        SendMessageW(view,EM_SETSEL,start,std::min(start+2,end));
        text_style(view,SCF_SELECTION,removed?colors.removed:colors.added,false);
        if(end>start+2){
          SendMessageW(view,EM_SETSEL,start+2,end);
          text_style(view,SCF_SELECTION,removed?colors.removed:colors.added,removed);
        }
      }
      start=end+1;
    }
  }
  SendMessageW(view,EM_EXSETSEL,0,reinterpret_cast<LPARAM>(&selection));
  SendMessageW(view,EM_SETSCROLLPOS,0,reinterpret_cast<LPARAM>(&scroll));
}

extern "C" void set_history_text(HWND view,const wchar_t* value) {
  RemovePropW(view,diffProperty);
  SendMessageW(view,EM_SETMARGINS,EC_LEFTMARGIN|EC_RIGHTMARGIN,MAKELPARAM(10,10));
  const auto ink = essay_native_colors().text;
  text_style(view,SCF_DEFAULT,ink);
  SetWindowTextW(view,value);
  text_style(view,SCF_ALL,ink);
}

extern "C" void show_diff(HWND view,const char* value) {
  auto source=Utf8ToWide(value);
  const auto colors=essay_native_colors();
  SetPropW(view,diffProperty,reinterpret_cast<HANDLE>(1));
  SendMessageW(view,EM_SETBKGNDCOLOR,0,colors.group);
  SendMessageW(view,EM_SETMARGINS,EC_LEFTMARGIN|EC_RIGHTMARGIN,MAKELPARAM(10,10));
  SendMessageW(view,EM_SETREADONLY,FALSE,0);
  SendMessageW(view,EM_EXLIMITTEXT,0,250000);
  SetWindowTextW(view,L"");
  size_t start=0;
  while(start<source.size()){
    size_t end=source.find(L'\n',start);
    auto line=source.substr(start,end-start);
    const bool removed=line.rfind(L"- ",0)==0 || line.rfind(L"− ",0)==0;
    const bool added=line.rfind(L"+ ",0)==0;
    if(removed || added) {
      std::wstring prefix=removed?L"− ":L"+ ";
      std::wstring body=line.size()>2?line.substr(2):L"";
      body+=L"\r";
      text_style(view,SCF_SELECTION,removed?colors.removed:colors.added,false);
      SendMessageW(view,EM_REPLACESEL,FALSE,reinterpret_cast<LPARAM>(prefix.c_str()));
      text_style(view,SCF_SELECTION,removed?colors.removed:colors.added,removed);
      SendMessageW(view,EM_REPLACESEL,FALSE,reinterpret_cast<LPARAM>(body.c_str()));
    } else {
      line+=L"\r";
      text_style(view,SCF_SELECTION,colors.text,false);
      SendMessageW(view,EM_REPLACESEL,FALSE,reinterpret_cast<LPARAM>(line.c_str()));
    }
    if(end==std::wstring::npos)break;
    start=end+1;
  }
  SendMessageW(view,EM_SETSEL,0,0);
  SendMessageW(view,EM_SCROLLCARET,0,0);
  SendMessageW(view,EM_SETREADONLY,TRUE,0);
}

extern "C" unsigned int frame_index(DRAWITEMSTRUCT* item){return item->itemID;}
extern "C" void draw_thumbnail(DRAWITEMSTRUCT* item,const char* file){
  if (!GdiplusSession::EnsureStarted() || item->itemID==UINT(-1)) return;
  bool selected=(item->itemState&ODS_SELECTED)!=0;
  RECT rect=item->rcItem;
  const auto colors = essay_native_colors();
  SetDCBrushColor(item->hDC,colors.canvas);
  FillRect(item->hDC,&rect,static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
  InflateRect(&rect,-3,-3);
  if(selected){
    draw_rounded_aa(item->hDC,rect.left,rect.top,rect.right-rect.left,rect.bottom-rect.top,8,colors.group);
  }
  InflateRect(&rect,-3,-3);
  TEXTMETRICW metrics{};
  GetTextMetricsW(item->hDC,&metrics);
  int caption=metrics.tmHeight+4;
  if(file){
    Gdiplus::Graphics g(item->hDC);
    g.SetInterpolationMode(Gdiplus::InterpolationModeHighQualityBilinear);
    draw(g,file,rect.left,rect.top,rect.right-rect.left,rect.bottom-rect.top-caption);
  }
  auto length=SendMessageW(item->hwndItem,LB_GETTEXTLEN,item->itemID,0);
  if(length<1||length>4096)return;
  std::vector<wchar_t> title(length+1);
  SendMessageW(item->hwndItem,LB_GETTEXT,item->itemID,reinterpret_cast<LPARAM>(title.data()));
  rect.top=rect.bottom-caption;
  SetBkMode(item->hDC,TRANSPARENT);
  SetTextColor(item->hDC,colors.text);
  DrawTextW(item->hDC,title.data(),-1,&rect,DT_CENTER|DT_END_ELLIPSIS|DT_SINGLELINE|DT_NOPREFIX);
}
