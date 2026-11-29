from pathlib import Path
from xml.etree import ElementTree as ET
from html.parser import HTMLParser
import re,json,subprocess
root=Path(__file__).resolve().parents[1]
base=root/'android-app/app/src/main/res'
res={lang:{node.attrib['name']:node.text for node in ET.parse(base/folder/'strings.xml').getroot()} for lang,folder in [('en','values'),('vi','values-vi')]}
assert len(res['en'])==len(res['vi']) and res['en'].keys()==res['vi'].keys(), 'Android locale keys mismatch'
for name, text in res['en'].items():
    assert text is not None and res['vi'][name] is not None, name
    assert sorted(re.findall(r'%\d+\$[sdf]',text))==sorted(re.findall(r'%\d+\$[sdf]',res['vi'][name])), name
references=set()
for p in (root/'android-app/app/src/main/java/com/filetransfersystem').glob('*.kt'):
    if p.name in ['MainActivity.kt','UploadForegroundService.kt','AppI18n.kt']:
        references.update(re.findall(r'R\.string\.([A-Za-z0-9_]+)',p.read_text()))
assert references.issubset(res['en']), f'Unknown Android resource keys: {references - res["en"].keys()}'
js=(root/'client_gui/src/i18n.js').read_text()
d=json.loads(js[js.index('export const translations = ')+len('export const translations = '):js.index(';\n\nconst LOCALE_KEY')])
assert d['en'].keys()==d['vi'].keys(), 'Desktop locale keys mismatch'
for p in ['client_gui/src/main.js','client_gui/src/index.html']:
    s=(root/p).read_text()
    keys=set(re.findall(r'\bt\(["\']([a-zA-Z_0-9]+)["\']',s))
    keys.update(re.findall(r'data-i18n(?:-placeholder|-default)?="([^"]+)"',s))
    assert keys.issubset(d['en']), f'Unknown desktop keys in {p}: {keys-d["en"].keys()}'
class CheckText(HTMLParser):
    def __init__(self):super().__init__();self.stack=[];self.missing=[]
    def handle_starttag(self,t,a):
        self.stack.append((t,dict(a).get('data-i18n')))
    def handle_endtag(self,t):
        if self.stack:self.stack.pop()
    def handle_data(self,value):
        if re.search('[àáạảãăâđéèêíóòôơúùưýỹ]',value,re.I) and not any(v for _,v in self.stack):
            self.missing.append(value.strip())
check=CheckText();check.feed((root/'client_gui/src/index.html').read_text())
assert not check.missing, f'Untranslated desktop HTML: {check.missing}'
assert (root/'README.md').read_text().startswith('# 📡 RTK UDP File Transfer System')
for path in ['README.md','client_gui/README.md','android-app/README.md','docs/README.md']:
    text=(root/path).read_text()
    assert not re.search('[àáạảãăâđéèêíóòôơúùưýỹ]',text,re.I), f'Vietnamese in English README: {path}'
for path in ['main.js','i18n.js']:
    subprocess.run(['node','--check',str(root/'client_gui/src'/path)],check=True)
print(f'PASS: Android {len(res["en"])} keys x2, desktop {len(d["en"])} keys x2; HTML/JS and README checks')
