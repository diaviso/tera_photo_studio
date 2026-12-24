# L'appareil est-il dans la liste officielle de LibRaw, et le decodage est-il plausible ?
import ctypes as C,os,glob,rawpy,numpy as np,sys
b=os.path.dirname(os.path.abspath(__file__)); L=C.CDLL(f'{b}/libraw/src/bin/libraw.dll'); L.libraw_cameraList.restype=C.POINTER(C.c_char_p); n=L.libraw_cameraCount(); p=L.libraw_cameraList(); cams=[p[i].decode() for i in range(n)]; print(n,'appareils dans la liste')
for k in ('R6 Mark','ILCE-7M5','ILCE-7M4','X-T30','A7 V','A7R V','Kiss F','iPhone','Pixel','Z6','Z5'): print(k,'->',[c for c in cams if k.lower() in c.lower()][:6])
for f in sys.argv[1:]:
    try:
        with rawpy.imread(f'{b}/raw/{f}') as r: print(f,'noir',r.black_level_per_channel,'blanc',r.white_level,'WB',[round(x,2) for x in r.camera_whitebalance],'matrice nulle',not np.any(r.rgb_xyz_matrix),r.sizes.width,r.sizes.height)
    except Exception as e: print(f,'ECHEC',type(e).__name__)
