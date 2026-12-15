"""ctypes driver for audio/natural.c: a LADSPA plugin run with a simulated clock and a synchronous
learner, so hours of learning replay in seconds and results are reproducible. No audio is kept."""
import ctypes, json, numpy as np, os, tempfile
from scipy.io import wavfile
FLOAT=ctypes.c_float; DATA=ctypes.POINTER(FLOAT)
class Desc(ctypes.Structure):
    _fields_=[("UniqueID",ctypes.c_ulong),("Label",ctypes.c_char_p),("Properties",ctypes.c_int),("Name",ctypes.c_char_p),
      ("Maker",ctypes.c_char_p),("Copyright",ctypes.c_char_p),("PortCount",ctypes.c_ulong),("PortDescriptors",ctypes.c_void_p),
      ("PortNames",ctypes.c_void_p),("PortRangeHints",ctypes.c_void_p),("ImplementationData",ctypes.c_void_p),
      ("instantiate",ctypes.CFUNCTYPE(ctypes.c_void_p,ctypes.c_void_p,ctypes.c_ulong)),
      ("connect_port",ctypes.CFUNCTYPE(None,ctypes.c_void_p,ctypes.c_ulong,DATA)),
      ("activate",ctypes.CFUNCTYPE(None,ctypes.c_void_p)),
      ("run",ctypes.CFUNCTYPE(None,ctypes.c_void_p,ctypes.c_ulong)),
      ("run_adding",ctypes.c_void_p),("set_run_adding_gain",ctypes.c_void_p),("deactivate",ctypes.c_void_p),
      ("cleanup",ctypes.CFUNCTYPE(None,ctypes.c_void_p))]
R=16000
def rd(p):
    r,x=wavfile.read(p); assert r==R
    dt=x.dtype
    return x.astype(np.float64)/(2**31 if dt==np.int32 else 32768.0)
class Engine:
    def __init__(self, so, cam=0, mode=0, maxatt=20.0, hp=12.0, ndir=None, sync=True, t0=1.8e9, tz=None):
        if tz is not None: os.environ['TZ']=tz
        import time; time.tzset()
        if ndir: os.environ['NATURAL_DIR']=ndir
        self.lib=ctypes.CDLL(so)
        self.lib.ladspa_descriptor.restype=ctypes.POINTER(Desc)
        self.lib.natural_test_set_time.argtypes=[ctypes.c_double]
        self.lib.natural_test_set_sync.argtypes=[ctypes.c_int]
        self.lib.natural_test_status.argtypes=[ctypes.c_void_p,ctypes.c_char_p,ctypes.c_int]
        self.lib.natural_test_set_sync(1 if sync else 0)
        self.t=t0; self.lib.natural_test_set_time(self.t)
        self.d=self.lib.ladspa_descriptor(0); d=self.d.contents
        self.h=d.instantiate(self.d,R)
        self.ctl=[FLOAT(cam),FLOAT(mode),FLOAT(maxatt),FLOAT(hp)]
        self.inb=(FLOAT*4096)(); self.outb=(FLOAT*4096)()
        d.connect_port(self.h,0,self.inb); d.connect_port(self.h,1,self.outb)
        for i,c in enumerate(self.ctl): d.connect_port(self.h,2+i,ctypes.pointer(c))
        d.activate(self.h)
    def set(self,mode=None,maxatt=None,hp=None):
        if mode is not None: self.ctl[1].value=mode
        if maxatt is not None: self.ctl[2].value=maxatt
        if hp is not None: self.ctl[3].value=hp
    def process(self,x,block=1024,clock=True):
        x=np.asarray(x,dtype=np.float32); out=np.empty_like(x); d=self.d.contents
        for i in range(0,len(x),block):
            n=min(block,len(x)-i)
            ctypes.memmove(self.inb,x[i:i+n].ctypes.data,n*4)
            if clock: self.t+=n/R; self.lib.natural_test_set_time(self.t)
            d.run(self.h,n)
            ctypes.memmove(out[i:i+n].ctypes.data,self.outb,n*4)
        return out.astype(np.float64)
    def advance(self,seconds):
        self.t+=seconds; self.lib.natural_test_set_time(self.t)
    def status(self):
        b=ctypes.create_string_buffer(16384); self.lib.natural_test_status(self.h,b,16384)
        return json.loads(b.value.decode())
    def close(self):
        self.d.contents.cleanup(self.h)
