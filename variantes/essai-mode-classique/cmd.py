# usage : cmd.py sortie.png app:NOM | asm:NOM | code hexa ...
import sys; from dusb import *
t=Ti()
try:
    t.debut()
    for a in sys.argv[2:]:
        if ':' in a:
            q,n=a.split(':'); n=n.encode(); t.envoyer(0x11,bytes([0,len(n)])+n+b'\0'+bytes([{'app':2,'asm':1,'prgm':0}[q]]))
            ty,_=t.recevoir(); print(a,hex(ty))
        else: print(a,hex(t.touche(int(a,16))))
        time.sleep(.6)
    time.sleep(.6); print(t.ecran(sys.argv[1]))
except Exception as e: print('ECHEC',type(e).__name__,e)
finally: t.fermer()
