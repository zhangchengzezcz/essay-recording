// Keep the original private GDI+ session and encoders in one translation unit.
#include "writing_process_native.cpp"
using namespace writing_process;
static thread_local std::string text;
extern "C" {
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
  Gdiplus::Graphics g(item->hDC);g.Clear(Gdiplus::Color(234,237,239));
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
extern "C" void show_diff(HWND view,const char* value) {
  auto source=Utf8ToWide(value);
  SendMessageW(view,EM_SETREADONLY,FALSE,0);
  SendMessageW(view,EM_EXLIMITTEXT,0,250000);
  SetWindowTextW(view,L"");
  CHARFORMAT2W style{};
  style.cbSize=sizeof(style);
  style.dwMask=CFM_COLOR|CFM_STRIKEOUT;
  HIGHCONTRASTW contrast{sizeof(contrast)};
  SystemParametersInfoW(SPI_GETHIGHCONTRAST,sizeof(contrast),&contrast,0);
  size_t start=0;
  while(start<source.size()){
    size_t end=source.find(L'\n',start);
    auto line=source.substr(start,end-start);
    const bool removed=line.rfind(L"- ",0)==0;
    const bool added=line.rfind(L"+ ",0)==0;
    style.dwEffects=removed?CFE_STRIKEOUT:0;
    style.crTextColor=(contrast.dwFlags&HCF_HIGHCONTRASTON)?GetSysColor(COLOR_WINDOWTEXT):
        removed?RGB(174,38,32):added?RGB(14,111,58):GetSysColor(COLOR_WINDOWTEXT);
    SendMessageW(view,EM_SETCHARFORMAT,SCF_SELECTION,reinterpret_cast<LPARAM>(&style));
    line+=L"\r";
    SendMessageW(view,EM_REPLACESEL,FALSE,reinterpret_cast<LPARAM>(line.c_str()));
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
  FillRect(item->hDC,&rect,GetSysColorBrush(selected?COLOR_HIGHLIGHT:COLOR_WINDOW));
  InflateRect(&rect,-4,-4);
  TEXTMETRICW metrics{};
  GetTextMetricsW(item->hDC,&metrics);
  int caption=metrics.tmHeight+3;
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
  SetTextColor(item->hDC,GetSysColor(selected?COLOR_HIGHLIGHTTEXT:COLOR_WINDOWTEXT));
  DrawTextW(item->hDC,title.data(),-1,&rect,DT_CENTER|DT_END_ELLIPSIS|DT_SINGLELINE|DT_NOPREFIX);
}
