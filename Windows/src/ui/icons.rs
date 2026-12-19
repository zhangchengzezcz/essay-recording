use super::{draw::*, theme::Color};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Plus,
    Import,
    Grid,
    Capture,
    Timeline,
    Versions,
    Books,
    Share,
    Archive,
    Menu,
    Options,
    Cam,
    Pause,
    Play,
    Stop,
    Record,
    UpDown,
    Down,
    Left,
    Right,
    Close,
    Check,
    Trash,
    Image,
    Photos,
    Document,
    Folder,
    FolderAdd,
    Search,
    Refresh,
    Film,
    Storyboard,
    Report,
    Link,
    Pin,
    Spark,
    Warning,
    Clock,
    Person,
    Book,
    Leaf,
    Moon,
    Cat,
    Pencil,
}
pub const AVATARS: [Icon; 6] = [
    Icon::Person,
    Icon::Book,
    Icon::Leaf,
    Icon::Moon,
    Icon::Cat,
    Icon::Pencil,
];

impl Canvas {
    pub fn icon(&self, area: Rect, icon: Icon, size: f32, c: Color) {
        use Icon::*;
        let r = area.center(size, size);
        let s = size / 24.;
        let stroke = if size < 16. {
            1.85
        } else if size < 28. {
            1.65
        } else {
            1.45
        };
        let line = |p| self.path(r, p, c, stroke);
        let solid = |p| self.path(r, p, c, 0.);
        let dot = |x: f32, y: f32, a: f32| self.circle(r.x + x * s, r.y + y * s, a * s, c);
        let tile = |x: f32, y: f32, w: f32, h: f32, round: f32| {
            self.border(r.at(x * s, y * s, w * s, h * s), round * s, c, stroke * s)
        };
        let box_fill = |x: f32, y: f32, w: f32, h: f32, round: f32| {
            self.fill(r.at(x * s, y * s, w * s, h * s), round * s, c)
        };
        match icon {
            Plus=>line("M 12 4 12 20 M 4 12 20 12"),
            Import|Share=>{
                line("M 7 8 5 8 C 3.8 8 3 9 3 10 L 3 19 C 3 20.5 4 21 5 21 L 19 21 C 20 21 21 20 21 19 L 21 10 C 21 9 20 8 19 8 L 17 8");
                if icon==Import{line("M 12 1.5 12 15 M 7.7 11 12 15.5 16.3 11")}else{line("M 12 2 12 15 M 8 6 12 2 16 6")}
            }
            Grid|Storyboard=>{
                for x in [2.,13.5]{for y in [2.,13.5]{tile(x,y,8.5,8.5,2.)}}
            }
            Capture=>{
                line("M 2 8 2 5 C 2 3 3 2 5 2 L 8 2 M 16 2 19 2 C 21 2 22 3 22 5 L 22 8 M 22 16 22 19 C 22 21 21 22 19 22 L 16 22 M 8 22 5 22 C 3 22 2 21 2 19 L 2 16");
                box_fill(5.,8.,14.,9.,2.);
                box_fill(9.,6.,6.,4.,1.5);
                self.circle(r.cx(),r.cy()+s,2.9*s,0xffffff);
                dot(12.,13.,1.7)
            }
            Timeline|Refresh=> {
                line("M 3 12 C 3 6.8 7 3 12 3 17 3 21 7 21 12 21 17 17 21 12 21 9 21 6.7 19.8 5.3 18 M 0.9 9 3 13 6.2 9.5");
                if icon==Timeline{line("M 12 7 12 12 15.5 15.5")}
            }
            Clock=>{tile(2.,2.,20.,20.,10.);line("M 12 6 12 12 16 15")}
            Versions=>{
                line("M 3 8 C 3 7 4 6 5 6 L 11 6 16 11 16 20 C 16 21 15 22 14 22 L 5 22 C 4 22 3 21 3 20 Z M 11 6 11 11 16 11 M 8 6 8 4 C 8 3 9 2 10 2 L 16 2 21 7 21 16 C 21 17 20 18 19 18 L 16 18 M 16 2 16 7 21 7");
            }
            Books=>{tile(1.,4.,5.6,18.,1.4);tile(8.,2.,5.6,20.,1.4);line("M 3 8 5 8 M 10 17 12 17 M 15 6 19 5 22.7 20.5 18.5 21.5 Z")}
            Archive=>{tile(1.,2.,22.,6.,2.);line("M 3 8 3 19 C 3 21 4 22 6 22 L 18 22 C 20 22 21 21 21 19 L 21 8 M 9 12 15 12")}
            Menu=>{tile(1.5,1.5,21.,21.,10.5);for x in [7.,12.,17.]{dot(x,12.,1.4)}}
            Options=>{line("M 2 5 12 5 M 17 5 22 5 M 2 12 5 12 M 10 12 22 12 M 2 19 13 19 M 18 19 22 19");
                for(x,y)in[(14.5,5.),(7.5,12.),(15.5,19.)]{tile(x-2.8,y-2.8,5.6,5.6,2.8)}}
            Cam=>{line("M 2 8 C 2 7 3 6 4 6 L 7 6 9 3 15 3 17 6 20 6 C 21 6 22 7 22 8 L 22 18 C 22 20 21 20 20 20 L 4 20 C 3 20 2 20 2 18 Z");tile(7.,8.,10.,10.,5.)}
            Record=>{for(v,col)in [(58.,0xffffff),(52.,0x173d8a),(42.,0xffffff),(34.,0xff3b30)]{self.circle(r.cx(),r.cy(),size*v/116.,col)}}
            Pause=>{box_fill(5.,3.,5.,18.,1.5);box_fill(14.,3.,5.,18.,1.5)}
            Play=>solid("M 5 3 C 5 1 7 1 8 2 L 21 10.5 C 22 11 22 13 21 13.5 L 8 22 C 7 23 5 23 5 21 Z"),
            Stop=>box_fill(4.,4.,16.,16.,3.),
            Down=>self.path(r,"M 6 9 12 15 18 9",c,2.3),
            UpDown=>self.path(r,"M 7 9 12 4 17 9 M 7 15 12 20 17 15",c,2.3),
            Left=>self.path(r,"M 15 4 7 12 15 20",c,2.3),
            Right=>self.path(r,"M 9 4 17 12 9 20",c,2.3),
            Close=>self.path(r,"M 5 5 19 19 M 5 19 19 5",c,2.3),
            Check=>self.path(r,"M 4 12 10 19 20 5",c,2.9),
            Trash=>line("M 3 5 21 5 M 9 5 9 2 15 2 15 5 M 5 6 6 20 C 6 21 7 22 8 22 L 16 22 C 17 22 18 21 18 20 L 19 6 M 10 9 10 18 M 14 9 14 18"),
            Image|Photos=>{
                if icon==Photos{line("M 4 18 3.2 18 1 5 C 1 4 1.5 3.7 3 3.5 L 16 1.5 C 17 1.5 17.5 2 18 3 L 18.5 5")}
                let a=if icon==Photos{6.}else{1.};let b=if icon==Photos{6.}else{3.};
                let img=r.at(a*s,b*s,(23.-a)*s,(21.-b)*s);
                self.border(img,2.8*s,c,stroke*s);
                self.circle(img.x+img.w*0.3,img.y+img.h*0.33,img.h*0.105,c);
                self.path(img,"M 1 18 7 12 11 15 16 9 23 16 23 21 1 21 Z",c,0.);
            }
            Document|Report=>{
                line("M 4 4 C 4 2 5 1.5 6 1.5 L 14 1.5 20 7.5 20 20 C 20 22 19 22.5 18 22.5 L 6 22.5 C 4 22.5 4 21.5 4 20 Z M 14 2 14 8 20 8 M 8 12 16 12 M 8 16 16 16");
                if icon==Report{tile(13.,13.,8.,8.,4.);line("M 20 20 23 23")}
            }
            Folder|FolderAdd=>{
                line("M 1.5 6 C 1.5 5 2 4 4 4 L 9 4 11.5 6.5 20 6.5 C 22 6.5 22.5 7 22.5 9 L 22.5 18 C 22.5 20 22 20 20 20 L 4 20 C 2 20 1.5 20 1.5 18 Z M 1.5 9 22 9");
                if icon==FolderAdd{line("M 12 12 12 17 M 9.5 14.5 14.5 14.5")}
            }
            Search=>{tile(2.,2.,16.,16.,8.);self.path(r,"M 15.6 15.6 22 22",c,2.3)}
            Film=>{tile(1.,4.,22.,16.,1.8);line("M 5.5 5 5.5 19 M 18.5 5 18.5 19 M 5.5 12 18.5 12");for y in [8.,12.,16.]{self.line(r.x+2.*s,r.y+y*s,r.x+5.*s,r.y+y*s,c,s);self.line(r.x+19.*s,r.y+y*s,r.x+22.*s,r.y+y*s,c,s)}}
            Link=>line("M 10 14 14 10 M 12 6 14 4 C 19 -1 25 6 20 11 L 17 14 C 15 16 13 16 11 15 M 12 18 10 20 C 5 25 -1 18 4 13 L 7 10 C 9 8 11 8 13 9"),
            Pin=>solid("M 7 2 17 2 16 10 20 14 20 16 13 16 12 23 11 16 4 16 4 14 8 10 Z"),
            Spark=>solid("M 10 2 C 11 10 11 11 19 12 11 13 11 14 10 22 9 14 8 13 1 12 8 11 9 10 10 2 Z M 19 1 20 4 23 5 20 6 19 9 18 6 15 5 18 4 Z"),
            Warning=>{line("M 2 20 12 2 22 20 Z M 12 8 12 13");dot(12.,16.5,1.)}
            Person=>{dot(12.,7.,5.);solid("M 1.6 20 C 1.6 12 22.4 12 22.4 20 22.4 21.4 21.5 22 20 22 L 4 22 C 2.5 22 1.6 21.4 1.6 20 Z")}
            Book=>solid("M 1 4 C 4 2 8 2 11.4 4 L 11.4 21 C 8 19 5 19 1 21 Z M 23 4 C 20 2 16 2 12.6 4 L 12.6 21 C 16 19 19 19 23 21 Z"),
            Leaf=>solid("M 2 1 C 6 8 22 -1 21 16 16 10 11 13 6 8 9 15 21 9 23 21 L 21 22 C 20 19 20 18 18 17 6 22 1 13 2 1 Z"),
            Moon=>solid("M 9 3 C 1 17 16 21 21 13 21 24 4 26 2 14 1 9 4 5 9 3 Z M 15 1 16 6 20 7 16 8 15 12 14 8 10 7 14 6 Z M 21 1 21.5 3 24 4 21.5 5 21 7 20.5 5 18 4 20.5 3 Z"),
            Cat=>{solid("M 4 10 C 7 6 13 12 16 7 L 17 3 19 5 21 3 23 8 20 11 19 15 20 21 17 21 15 15 9 15 7 20 7 21 4 21 5 16 Z");line("M 5 12 C -1 8 0.5 2.5 5 3 7 3 8 5 7 6")}
            Pencil=>{solid("M 12 1 16 10 8 10 Z");line("M 9 10 6 22 M 15 10 18 22 M 8 13 16 13")}
        }
    }
}
