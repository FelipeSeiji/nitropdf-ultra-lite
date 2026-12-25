"""Create a reproducible six-page PDF with independent JPEG streams."""
from pathlib import Path
import subprocess
jpg=subprocess.check_output(['convert','-size','2400x3200','gradient:#f08833-#1268bd','-fill','#233355','-draw','rectangle 180,190 1480,560','-quality','92','jpeg:-'])
assert len(jpg)>32768
objects=[]
def add(b):
 objects.append(b if isinstance(b,bytes) else b.encode())
 return len(objects)
def stream(data,opts=''):
 return add(f'<< {opts} /Length {len(data)} >>\nstream\n'.encode()+data+b'\nendstream')
add('<< /Type /Catalog /Pages 2 0 R >>')
add('')
pages=[]
for j in range(6):
 im=stream(jpg,'/Type /XObject /Subtype /Image /Width 2400 /Height 3200 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode')
 c=stream(b'q 600 0 0 800 0 0 cm /Img Do Q')
 pages.append(add(f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents {c} 0 R /Resources << /XObject << /Img {im} 0 R >> >> >>'))
objects[1]=('<< /Type /Pages /Count 6 /Kids ['+' '.join(f'{n} 0 R' for n in pages)+'] >>').encode()
with open('jpeg.pdf','wb') as f:
 f.write(b'%PDF-1.5\n')
 offsets=[]
 for i,o in enumerate(objects,1):
  offsets.append(f.tell());f.write(f'{i} 0 obj\n'.encode()+o+b'\nendobj\n')
 x=f.tell()
 f.write(f'xref\n0 {len(objects)+1}\n0000000000 65535 f \n'.encode())
 for pos in offsets:f.write(f'{pos:010d} 00000 n \n'.encode())
 f.write(f'trailer\n<< /Root 1 0 R /Size {len(objects)+1} >>\nstartxref\n{x}\n%%EOF\n'.encode())
