"""Annotations des captures du mode d'emploi : cadres orange (rouge pour les erreurs), pastilles numérotées, zooms.
Lance d'abord captures.py. Le rapport PDF (11_report_*.png) se fabrique à part avec bandua-cli et pdftoppm."""
from PIL import Image, ImageDraw, ImageFont
import json, os, pathlib
ROOT=pathlib.Path(__file__).resolve().parents[2]
OUT=ROOT/"docs"/"tools"/"out"; GUIDE=ROOT/"docs"/"guide"
ORANGE=(240,166,64); RED=(240,82,79)
F="/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
GUIDE.mkdir(exist_ok=True)
def union(bs): return [min(b[0] for b in bs),min(b[1] for b in bs),max(b[2] for b in bs),max(b[3] for b in bs)]
def frame(d,b,n,col,W,H,s=1.0,pad=8):
    pad=b[4] if len(b)>4 else pad
    p=pad*s; x0,y0,x1,y1=b[0]-p,b[1]-p,b[2]+p,b[3]+p
    x0=max(x0,3);y0=max(y0,3);x1=min(x1,W-4);y1=min(y1,H-4)
    d.rounded_rectangle((x0,y0,x1,y1),radius=int(14*s),outline=col,width=max(4,int(5*s)))
    if n:
        r=int(24*s)
        if len(b)>5 and b[5]=="left": cx=max(x0,r+6); cy=(y0+y1)/2
        elif len(b)>5 and b[5]=="right": cx=min(x1,W-r-6); cy=(y0+y1)/2
        elif (y1-y0)<90*s:
            cx=min(x1-r,W-r-6); cy=y1+r+4
            if cy+r>H: cy=y0-r-4
        else: cx=min(x1,W-r-6); cy=(y0+y1)/2
        d.ellipse((cx-r,cy-r,cx+r,cy+r),fill=col)
        f=ImageFont.truetype(F,int(28*s)); t=str(n); tw=d.textlength(t,font=f)
        d.text((cx-tw/2,cy-int(17*s)),t,font=f,fill=(20,16,5))
def dim(img,boxes,pad=8,alpha=115):
    ov=Image.new("L",img.size,alpha); od=ImageDraw.Draw(ov)
    for x0,y0,x1,y1 in boxes: od.rounded_rectangle((x0-pad,y0-pad,x1+pad,y1+pad),14,fill=0)
    return Image.composite(Image.new("RGB",img.size,(0,0,0)),img,ov)
def make(out,src,lang,marks,crop=None,margin=40,col=ORANGE,dimbg=True,maxw=1400):
    img=Image.open(OUT/f"{src}_{lang}.png").convert("RGB"); R=json.load(open(OUT/f"{src}_{lang}.json"))
    boxes=[list(R[k] if isinstance(k,str) else k(R))+list(m[2:]) for m in marks for k in [m[0]]]
    if dimbg and not crop: img=dim(img,[b[:4] for b in boxes])
    s=1.0
    if crop:
        c=union([(R[k] if isinstance(k,str) else k(R)) for k in crop])
        c=[max(0,c[0]-margin),max(0,c[1]-margin),min(img.width,c[2]+margin),min(img.height,c[3]+margin)]
        img=img.crop(c); s=min(2.0,maxw/img.width)
        img=img.resize((int(img.width*s),int(img.height*s)),Image.LANCZOS)
        boxes=[[(b[0]-c[0])*s,(b[1]-c[1])*s,(b[2]-c[0])*s,(b[3]-c[1])*s]+b[4:] for b in boxes]
    d=ImageDraw.Draw(img)
    for b,(n) in zip(boxes,[m[1] for m in marks]): frame(d,b,n,col,img.width,img.height,s=1.0 if not crop else max(1.0,s*0.8))
    if img.width>1440: img=img.resize((1440,round(img.height*1440/img.width)),Image.LANCZOS)
    img.quantize(256,method=Image.Quantize.MEDIANCUT,dither=Image.Dither.NONE).save(GUIDE/f"{out}_{lang}.png",optimize=True)
select=lambda R:[R["algo"][0],R["algo"][1],R["reread"][0]-14,R["algo"][3]]
for L in ["fr","en","es"]:
    make("01_interface","ready",L,[("src",1),("dests",2),("ident",3),("algo",4),("reverifyBtn",5),("dash",6,-6),("clips",7,-6),("log",8,-6),("go",9,8,"left")])
    make("02_source","ready",L,[("src",None)],crop=["src"])
    make("03_destinations","ready",L,[("dest1",1),("addDest",2)],crop=["dests"])
    make("04_identification","ready",L,[("card",1),("fname",2)],crop=["ident"])
    make("05_verification","ready",L,[(select,1),("reread",2)],crop=["algo","reverifyBtn"],margin=80)
    make("06_start","ready",L,[("footText",1),("go",2,8,"left")])
    make("07_progress","offload",L,[("ring",1),("metrics",2),("bars",3),("activeRow",4),("go",5,8,"left")])
    make("08_verified","verified",L,[("ring",1),("banner",2),(lambda R:union([R["openPdf"],R["reveal"],R["go"]]),3,8,"left")])
    make("09_reverify_button","ready",L,[("reverifyBtn",None)],crop=["algo","aboutBtn"],margin=30)
    make("10_reverify_error","reverify_err",L,[("errRow",1),("banner",2)],col=RED)
    make("00_welcome","welcome",L,[("warn",1),("mclose",2)],dimbg=False)
    make("12_update","update",L,[("verBadge",None,6)],crop=["verBadge","aboutBtn"],margin=24,maxw=900)
    make("13_settings","settings",L,[("optUpdate",1,8,"right"),("optSound",2,8,"right")],crop=["box"],margin=24)
    make("14_done","done",L,[("meject",1,8,"right"),("mpdf",2,8,"left")],crop=["box"],margin=24)
print("images écrites dans", GUIDE)
