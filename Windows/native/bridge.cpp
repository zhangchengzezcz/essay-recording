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
const char* snap(const char* id,const int* region,bool compare,const uint8_t** jpeg,size_t* size,uint32_t* dims){
  static thread_local std::vector<uint8_t> buffer;
  *jpeg=nullptr;*size=0;
  try{
    if(!desktop_available())return "桌面已锁定或切换";
    auto result=CaptureFullScreen(id,region,compare,1920,82);
    if(!result.ok){text=result.error;return text.c_str();}
    if(!desktop_available())return "桌面已锁定或切换";
    dims[0]=result.width; dims[1]=result.height;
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
