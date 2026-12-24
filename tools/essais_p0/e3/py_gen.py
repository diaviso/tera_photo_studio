import numpy as np,tifffile,sys
d=sys.argv[1]; a=np.random.default_rng(3).integers(0,65536,(512,768,3),dtype=np.uint16); a.astype('<u2').tofile(f'{d}/py_ref.raw')
tifffile.imwrite(f'{d}/py_lzw_pred.tif',a,compression='lzw',predictor=True,photometric='rgb'); tifffile.imwrite(f'{d}/py_tuiles.tif',a,tile=(256,256),compression='deflate',photometric='rgb')
tifffile.imwrite(f'{d}/py_bigendian.tif',a.astype('>u2'),byteorder='>',photometric='rgb'); tifffile.imwrite(f'{d}/py_bigtiff.tif',a,bigtiff=True,photometric='rgb'); tifffile.imwrite(f'{d}/py_planar.tif',a.transpose(2,0,1),planarconfig='separate',photometric='rgb')
