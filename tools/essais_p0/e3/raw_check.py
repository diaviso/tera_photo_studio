# Decode chaque RAW par rawpy (LibRaw 0.22.2) et par notre DLL compilee ; compare les donnees brutes du capteur.
import rawpy,numpy as np,cv2,glob,os,sys,time,ctypes as C
b=os.path.dirname(os.path.abspath(__file__)); L=C.CDLL(f'{b}/libraw/src/bin/libraw.dll'); L.libraw_version.restype=C.c_char_p; L.libraw_init.restype=C.c_void_p; L.libraw_strerror.restype=C.c_char_p
for f in('libraw_open_buffer','libraw_unpack','libraw_dcraw_process','libraw_close','libraw_set_output_bps','libraw_set_output_color','libraw_set_no_auto_bright'): getattr(L,f).argtypes=[C.c_void_p]+{'libraw_open_buffer':[C.c_void_p,C.c_size_t]}.get(f,[C.c_int] if '_set_' in f else [])
class P(C.Structure): _fields_=[('type',C.c_int),('h',C.c_ushort),('w',C.c_ushort),('c',C.c_ushort),('bits',C.c_ushort),('size',C.c_uint)]
L.libraw_dcraw_make_mem_image.restype=C.c_void_p; L.libraw_dcraw_make_mem_image.argtypes=[C.c_void_p,C.POINTER(C.c_int)]; L.libraw_dcraw_clear_mem.argtypes=[C.c_void_p]
print('DLL',L.libraw_version().decode(),'| rawpy',rawpy.libraw_version); T=[]
for f in sorted(glob.glob(f'{b}/raw/*.*')):
    n=os.path.basename(f); d=open(f,'rb').read()
    try:
        t=time.time()
        with rawpy.imread(f) as r: a=r.postprocess(output_bps=16,no_auto_bright=True,use_camera_wb=False,output_color=rawpy.ColorSpace.sRGB); m=(r.sizes.raw_width,r.sizes.raw_height); cam=r.postprocess(half_size=True,use_camera_wb=True)
        t1=time.time()-t
    except Exception as e: print(f'{n:34} rawpy ECHEC {type(e).__name__} {e}'); a=None
    h=L.libraw_init(0); q=C.create_string_buffer(d,len(d)); e=L.libraw_open_buffer(h,q,len(d)) or L.libraw_unpack(h)
    if e: print(f'{n:34} DLL ECHEC {L.libraw_strerror(e).decode()}'); L.libraw_close(h); continue
    L.libraw_set_output_bps(h,16); L.libraw_set_output_color(h,1); L.libraw_set_no_auto_bright(h,1); e=L.libraw_dcraw_process(h); k=C.c_int(0); p=L.libraw_dcraw_make_mem_image(h,C.byref(k)); s=C.cast(p,C.POINTER(P))[0]
    z=np.frombuffer(C.string_at(p+P.size.offset+4,s.size),np.uint16).reshape(s.h,s.w,s.c); L.libraw_dcraw_clear_mem(p); L.libraw_close(h)
    if a is not None: same=z.shape==a.shape; x=np.abs(z.astype(int)-a).max() if same else -1; print(f'{n:34} capteur {m[0]}x{m[1]} image {z.shape[1]}x{z.shape[0]} ecart max DLL/rawpy {x} ; {t1:.1f} s'); c=cam[...,::-1]; k=230/max(c.shape[:2]); c=cv2.resize(c,None,fx=k,fy=k,interpolation=cv2.INTER_AREA); o=np.full((255,235,3),35,np.uint8); o[:c.shape[0],:c.shape[1]]=c; cv2.putText(o,n[:28],(3,248),0,.38,(255,255,255),1); T.append(o)
while len(T)%5: T.append(np.zeros((255,235,3),np.uint8))
cv2.imwrite(f'{b}/planche_raw.jpg',np.vstack([np.hstack(T[i:i+5]) for i in range(0,len(T),5)]))
