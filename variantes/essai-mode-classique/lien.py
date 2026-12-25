import ctypes as C, ctypes.wintypes as W
k=C.WinDLL('kernel32',use_last_error=True)
k.CreateFileW.restype=W.HANDLE; k.CreateFileW.argtypes=[W.LPCWSTR,W.DWORD,W.DWORD,W.LPVOID,W.DWORD,W.DWORD,W.HANDLE]
k.CloseHandle.argtypes=[W.HANDLE]
P=r'\\?\USB#VID_0451&PID_E008#8&ef6451e&0&8#{55f99880-aaea-48a6-84a1-0f881ec35799}'
def ouvrir(s=''):
    h=k.CreateFileW(P+s,0xC0000000,3,None,3,0x40000000,None)
    return h if h and h!=W.HANDLE(-1).value else -C.get_last_error()
if __name__=='__main__':
    for s in ('',r'\PIPE00',r'\PIPE01',r'\0',r'\1'):
        h=ouvrir(s); print(repr(s),h)
        if h>0: k.CloseHandle(h)
