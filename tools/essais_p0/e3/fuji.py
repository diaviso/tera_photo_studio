import sys,os,runpy,numpy as np,rawpy,ctypes as C,glob
b=os.path.dirname(os.path.abspath(__file__)); L=C.CDLL(f'{b}/libraw/src/bin/libraw.dll'); L.libraw_init.restype=C.c_void_p
for f in('libraw_open_buffer','libraw_unpack','libraw_dcraw_process','libraw_close','libraw_set_output_bps','libraw_set_output_color','libraw_set_no_auto_bright','libraw_set_demosaic'): getattr(L,f).argtypes=[C.c_void_p]+{'libraw_open_buffer':[C.c_void_p,C.c_size_t]}.get(f,[C.c_int] if '_set_' in f else [])
class P(C.Structure): _fields_=[('type',C.c_int),('h',C.c_ushort),('w',C.c_ushort),('c',C.c_ushort),('bits',C.c_ushort),('size',C.c_uint)]
L.libraw_dcraw_make_mem_image.restype=C.c_void_p; L.libraw_dcraw_make_mem_image.argtypes=[C.c_void_p,C.POINTER(C.c_int)]
d=open(f'{b}/raw/Fujifilm_X_T30_III.raf','rb').read(); q=C.create_string_buffer(d,len(d))
def dll(dm):
    h=L.libraw_init(0); assert not(L.libraw_open_buffer(h,q,len(d)) or L.libraw_unpack(h)); L.libraw_set_output_bps(h,16); L.libraw_set_output_color(h,1); L.libraw_set_no_auto_bright(h,1)
    if dm is not None: L.libraw_set_demosaic(h,dm)
    L.libraw_dcraw_process(h); k=C.c_int(0); p=L.libraw_dcraw_make_mem_image(h,C.byref(k)); s=C.cast(p,C.POINTER(P))[0]; z=np.frombuffer(C.string_at(p+16,s.size),np.uint16).reshape(s.h,s.w,s.c).astype(int); L.libraw_close(h); return z
def rp(dm):
    with rawpy.imread(f'{b}/raw/Fujifilm_X_T30_III.raf') as r: return r.postprocess(output_bps=16,no_auto_bright=True,output_color=rawpy.ColorSpace.sRGB,**({} if dm is None else {'demosaic_algorithm':rawpy.DemosaicAlgorithm(dm)})).astype(int)
A=dll(None); B=dll(None); R=rp(None)
D=lambda x,y:(int(np.abs(x-y).max()),round(float((np.abs(x-y)>2).any(-1).mean()*100),4))
print('ecart max, % pixels >2 | DLL/DLL',D(A,B),'DLL/rawpy',D(A,R)); w=np.argwhere((np.abs(A-R)>2).any(-1)); print('zone des ecarts',w.min(0),w.max(0),'colonnes distinctes',len(np.unique(w[:,1])))
