# Génère assets/icon.png, .ico et .icns : python assets/make_icon.py assets
import math, sys
from PIL import Image, ImageDraw, ImageChops, ImageFilter
S=4; N=1024*S; C=N/2
u=lambda v:v*S
COL=(255,255,255,255)  # couleur unique de l'icône (blanc)
im=Image.new("RGBA",(N,N),(0,0,0,0)); d=ImageDraw.Draw(im)
# engrenage : dents + couronne
teeth=28
for i in range(teeth):
    a=2*math.pi*i/teeth; w=0.075
    pts=[]
    for da,r in ((-w,420),(-w*0.7,492),(w*0.7,492),(w,420)):
        pts.append((C+u(r)*math.cos(a+da), C+u(r)*math.sin(a+da)))
    d.polygon(pts,fill=COL)
d.ellipse([C-u(440),C-u(440),C+u(440),C+u(440)],fill=COL)
d.ellipse([C-u(372),C-u(372),C+u(372),C+u(372)],fill=(0,0,0,0))  # centre transparent
# arbre dans un calque découpé au disque
t=Image.new("RGBA",(N,N),(0,0,0,0)); dt=ImageDraw.Draw(t)
P=lambda x,y:(u(x),u(y))
# tronc
dt.polygon([P(470,900),P(554,900),P(540,700),P(530,560),P(494,560),P(484,700)],fill=COL)
# feuillage : grappe de boules (chaque boule = deux ellipses qui l'arrondissent)
for x,y,r in [(512,330,150),(380,400,125),(645,395,125),(300,500,95),(725,495,95),(512,470,140),(420,300,105),(605,295,105)]:
    dt.ellipse([u(x-r),u(y-r+18),u(x+r),u(y+r+18)],fill=COL)
    dt.ellipse([u(x-r+10),u(y-r),u(x+r-10),u(y+r-16)],fill=COL)
mask=Image.new("L",(N,N),0); ImageDraw.Draw(mask).ellipse([C-u(336),C-u(336),C+u(336),C+u(336)],fill=255)
t.putalpha(ImageChops.multiply(t.getchannel("A"),mask))
im.alpha_composite(t)
def outlined(size):
    """Icône à `size` px avec un contour sombre d'épaisseur adaptée (≥ 1 px) pour les fonds clairs."""
    w=im.resize((size,size),Image.LANCZOS)
    halo=w.getchannel("A")
    for _ in range(max(1,round(size/100))):
        halo=halo.filter(ImageFilter.MaxFilter(3))
    under=Image.new("RGBA",w.size,(28,28,34,255)); under.putalpha(halo)
    return Image.alpha_composite(under,w)
big=outlined(1024)
out=sys.argv[1]
big.save(out+"/icon.png")
small=[outlined(s) for s in (16,24,32,48,64,128,256)]
small[-1].save(out+"/icon.ico",sizes=[(s.width,s.height) for s in small],append_images=small[:-1])
big.save(out+"/icon.icns")
pv=Image.new("RGBA",(760,300),(240,240,240,255)); x=10
for s in (256,128,64,32,16):
    r=outlined(s); pv.paste(r,(x,10),r); x+=s+20
dk=Image.new("RGBA",(760,140),(30,30,36,255)); x=10
for s in (128,64,32,16):
    r=outlined(s); dk.paste(r,(x,6),r); x+=s+20
pv.paste(dk,(0,160)); pv.save("target/icon_preview.png")
