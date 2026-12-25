# Synthetic six-page documents. Coordinates are in PDF points.
from pathlib import Path
def generate(kind):
 objects=[]
 def add(s):
  objects.append(s.encode('ascii'))
  return len(objects)
 def stream(s,attr=''):
  return add('<< '+attr+' /Length %d >>\nstream\n%s\nendstream'%(len(s),s))
 add('<< /Type /Catalog /Pages 2 0 R '+('/AcroForm 6 0 R' if kind=='campos' else '')+' >>')
 add('')
 add('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>')
 stream('0.6 g 15 650 150 120 re f 1 g 42 695 84 60 re f','/Type /XObject /Subtype /Form /BBox [0 0 600 780] /Group << /S /Transparency /CS /DeviceGray >>')
 add('<< /Type /ExtGState /ca 0.65 /CA 0.8 '+('/SMask << /S /Luminosity /G 4 0 R >>' if kind=='campos' else '')+' >>')
 add('')
 pages=[];fields=[]
 for i in range(6):
  s='0.96 0.97 1 rg 0 0 600 780 re f 0.08 0.14 0.3 rg 8 646 168 124 re f q 12 650 160 116 re W n /A gs '
  for j in range(20):
   x=10+j*8
   s+=f'0.1 0.85 0.75 RG 1.8 w {x} 640 m {x+55+i} 670 {x-45} 730 {x+4} 778 c S '
  s+='0.98 0.52 0.22 rg 35 663 m 60 748 130 762 142 686 c h f Q '
  if kind=='campos':
   s+=f'BT /F1 11 Tf 18 624 Td (Teste {i+1}) Tj ET '
   fields.append(add(f'<< /Type /Annot /Subtype /Widget /FT /Tx /T (Nome{i}) /Rect [14 586 160 610] /F 4 /V (Exemplo) /DA (/F1 12 Tf 0 g) >>'))
  content=stream(s)
  ann=f'/Annots [{fields[-1]} 0 R]' if fields else ''
  pages.append(add(f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 780] /Resources << /Font << /F1 3 0 R >> /ExtGState << /A 5 0 R >> >> /Contents {content} 0 R {ann} >>'))
 refs=lambda arr:' '.join(f'{i} 0 R' for i in arr)
 objects[1]=f'<< /Type /Pages /Count 6 /Kids [{refs(pages)}] >>'.encode()
 objects[5]=f'<< /Fields [{refs(fields)}] /DR << /Font << /F1 3 0 R >> >> /NeedAppearances true /DA (/F1 12 Tf 0 g) >>'.encode()
 buf=bytearray(b'%PDF-1.6\n'); offsets=[]
 for i,obj in enumerate(objects,1):
  offsets.append(len(buf));buf+=f'{i} 0 obj\n'.encode()+obj+b'\nendobj\n'
 n=len(buf);buf+=f'xref\n0 {len(objects)+1}\n0000000000 65535 f \n'.encode()
 for o in offsets:buf+=f'{o:010} 00000 n \n'.encode()
 buf+=f'trailer\n<< /Size {len(objects)+1} /Root 1 0 R >>\nstartxref\n{n}\n%%EOF\n'.encode()
 Path(kind+'.pdf').write_bytes(buf)
for name in ['vetores','campos']:generate(name)
