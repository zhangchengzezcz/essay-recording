import {writeFileSync} from 'node:fs'
import {fileURLToPath} from "node:url"
const base = fileURLToPath(new URL("../../Mac/Resources/EssayRecording.icon/", import.meta.url))
function part(key, name, art, glass=false){
 if(art)writeFileSync(base+"Assets/"+key+".svg",'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">'+art+'</svg>')
 return {"image-name":key+".svg",name,fill:"none",glass}
}
function sheet(key,name,x,y,w,h,angle,alpha){
return part(key,name,'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" rx="84" fill="#FFFFFF" fill-opacity="'+alpha+'" transform="rotate('+angle+' '+(x+w/2)+' '+(y+h/2)+')"/>',true)
}
function group(name,layers,opacity,light=false){return {name,layers,shadow:{kind:"neutral",opacity},specular:false,translucency:{enabled:light,value:light?.055:0}}}
const lines="<g opacity=\".82\" fill=\"none\" stroke=\"#0088FF\" stroke-width=\"17\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M370 465 C444 434 477 382 445 393 C414 403 390 484 440 459 C477 441 486 408 485 439 C484 474 523 417 536 441 C549 466 572 440 610 441 M651 452 C702 404 671 464 720 448 Q755 437 782 440 M370 561 C407 523 400 569 430 554 Q451 544 474 545 M517 561 C582 539 631 485 595 490 C564 495 534 576 589 551 C621 537 646 509 634 541 C623 569 671 519 687 541 C701 559 730 536 783 538\"/><path stroke-width=\"18\" d=\"M370 660 Q434 641 520 641 Q587 641 637 644\"/></g>"
const blue={solid:"srgb:0.00000,0.53333,1.00000,1.00000"}
const spec={"fill-specializations":[{value:blue},{appearance:"dark",value:blue}],groups:[
group("印刷与录制",[
part("Caption","彩蛋 · New York"),
part("Essay","Essay · Snell Roundhand Black"),
part("Dot","录制红点",'<circle cx="743" cy="281" r="34" fill="#FF3B30"/>'),
part("RecordRing","录制外圈",'<circle cx="743" cy="281" r="58" fill="#FFFFFF"/><circle cx="743" cy="281" r="52" fill="#173D8A"/><circle cx="743" cy="281" r="42" fill="#FFFFFF"/>'),
part("Lines","正文",lines)],0),
group("首页",[sheet("Front","白纸",301,164,550,612,0,.985)],.42,true),
group("中页",[sheet("Middle","中层纸",251,201,495,613,-8,.76)],.26,true),
group("底页",[sheet("Back","底层纸",202,246,449,598,-16,.53)],.22,true)
],"supported-platforms":{squares:"shared"}}
writeFileSync(base+"icon.json",JSON.stringify(spec,null,2))
