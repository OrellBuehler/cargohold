import { processMultipartFormdata } from '../../../compat/.payload/packages/payload/src/uploads/fetchAPI-multipart/index.ts'
import { writeFileSync } from 'node:fs'
const b='multipart/form-data; boundary=b'
const part=(head:string,body:string)=>`--b\r\n${head}\r\n\r\n${body}\r\n`
const cd=(x:string)=>`Content-Disposition: form-data; ${x}`
const end='--b--\r\n'
type C={name:string,type?:string,body:string|Uint8Array,options?:any}
const file=(name:string,body='x',type='text/plain')=>part(cd(`name="file"; filename=${name}`)+`\r\nContent-Type: ${type}`,body)
const cases:C[]=[
 {name:'payload',body:part(cd('name="_payload"'),'{"a":"ä"}')+end},
 {name:'payload twice',body:part(cd('name="_payload"'),'{"a":1}')+part(cd('name="_payload"'),'{"a":2}')+end},
 {name:'payload empty then set',body:part(cd('name="_payload"'),'')+part(cd('name="_payload"'),'{"a":2}')+end},
 {name:'latin1 field',body:Buffer.from(part(cd('name="_payload"')+'\r\nContent-Type: text/plain; charset=ISO-8859-1','{"a":"\xe4"}')+end,'latin1')},
 {name:'unknown charset',body:part(cd('name="_payload"')+'\r\nContent-Type: text/plain; charset=nope','{}')+end},
 {name:'unquoted',body:part(cd('name=_payload'),'{}')+end},
 {name:'upper case heads',body:part('CONTENT-DISPOSITION:FORM-DATA;NAME="_payload"','{}')+end},
 {name:'folded head',body:part('Content-Disposition: form-data;\r\n name="_payload"','{}')+end},
 {name:'file',body:file('"a.txt"','hello')+end},
 {name:'file with crlf',body:file('"a.txt"','a\r\n\r\n--c\r\n--')+end},
 {name:'file utf8 name',body:file('"grüße.png"','a','image/png')+end},
 {name:'file path',body:file('"C:\\dir\\a.txt"')+end},
 {name:'file dots',body:file('".."')+end},
 {name:'file preserve path',body:file('"d/a.txt"')+end,options:{preservePath:true}},
 {name:'file escaped',body:file('"a\\"b\\\\c\\d.txt"')+end},
 {name:'file extended',body:part(cd(`name="file"; filename="a.txt"; filename*=UTF-8''%e2%82%ac%20rates.txt`),'x')+end},
 {name:'file extended latin1',body:part(cd(`name="file"; filename*=iso-8859-1'en'%A3.txt`),'x')+end},
 {name:'file extended bad',body:part(cd(`name="file"; filename*=UTF-8''%zz.txt`),'x')+end},
 {name:'no name file',body:file('""','','application/octet-stream')+end},
 {name:'no name text',body:file('""','abc')+end},
 {name:'no name with data',body:file('""','abc','application/octet-stream')+end},
 {name:'octet field',body:part(cd('name="_payload"')+'\r\nContent-Type: application/octet-stream','{}')+end},
 {name:'glb',body:file('"a.glb"','x','application/octet-stream')+file('"a.gltf"','x','application/octet-stream')+end},
 {name:'two files',body:file('"a"')+file('"b"')+end},
 {name:'no part name',body:part(cd('filename="a"'),'x')+end},
 {name:'bad mime',body:file('"a"','x','nonsense')+end},
 {name:'mime params',body:file('"a"','x','Text/HTML; charset=utf-8')+end},
 {name:'mime bad params',body:file('"a"','x','text/html; charset')+end},
 {name:'no disposition',body:part('X: y','x')+file('"a"')+end},
 {name:'attachment',body:part('Content-Disposition: attachment; name="file"; filename="a"','x')+end},
 {name:'bad disposition',body:part(cd('name'),'x')+end},
 {name:'no head',body:'--b\r\n\r\nx\r\n'+end},
 {name:'bad head',body:part('a b: c','x')+end},
 {name:'preamble',body:'hi\r\n'+file('"a"')+end+'epilogue --b\r\n'},
 {name:'junk after boundary',body:'--b x\r\n'+file('"a"')+end},
 {name:'empty form',body:end},
 {name:'empty form with crlf',body:'\r\n--b--'},
 {name:'boundary twice',body:'--b\r\n--b--\r\n'},
 {name:'no end',body:file('"a"')},
 {name:'cut file',body:part(cd('name="file"; filename="a"'),'x').slice(0,-2)},
 {name:'wrong boundary',body:end,type:'multipart/form-data; boundary=c'},
 {name:'quoted boundary',body:file('"a"')+end,type:'multipart/form-data; boundary="b"'},
 {name:'no boundary',body:end,type:'multipart/form-data'},
 {name:'mixed',body:end,type:'multipart/mixed; boundary=b'},
 {name:'odd type',body:end,type:'multipart/form-data;  boundary=b'},
 {name:'files 3',body:file('"a"').repeat(3)+end},
 {name:'files 4',body:file('"a"').repeat(4)+end},
 {name:'fields 20',body:part(cd('name="a"'),'x').repeat(20)+end},
 {name:'fields 21',body:part(cd('name="a"'),'x').repeat(21)+end},
 {name:'parts 2 of 3',body:file('"a"').repeat(2)+end,options:{limits:{parts:3}}},
 {name:'parts 3 of 3',body:file('"a"').repeat(3)+end,options:{limits:{parts:3}}},
 {name:'parts 4 of 3',body:file('"a"').repeat(4)+end,options:{limits:{parts:3,files:9}}},
 {name:'field size below',body:part(cd('name="_payload"'),'12')+end,options:{limits:{fieldSize:3}}},
 {name:'field size exact',body:part(cd('name="_payload"'),'123')+end,options:{limits:{fieldSize:3}}},
 {name:'file size below',body:file('"a"','12')+end,options:{limits:{fileSize:3}}},
 {name:'file size exact',body:file('"a"','123')+end,options:{limits:{fileSize:3}}},
 {name:'file size over',body:file('"a"','1234')+end,options:{limits:{fileSize:3},responseOnLimit:'big'}},
 {name:'file truncated',body:file('"a"','1234')+file('"b"','1')+end,options:{limits:{fileSize:3},abortOnLimit:false}},
 {name:'request size exact',body:end,options:{requestSizeLimit:end.length}},
 {name:'request size over',body:end,options:{requestSizeLimit:end.length-1}},
 {name:'request size epilogue',body:end+'xxxx',options:{requestSizeLimit:end.length+1}},
 {name:'safe',body:file('"my file (1).final.jpeg"')+end,options:{safeFileNames:true}},
 {name:'safe extension',body:file('"my file (1).final.jpeg"')+end,options:{safeFileNames:true,preserveExtension:true}},
 {name:'safe extension 4',body:file('"my file (1).final.jpeg"')+end,options:{safeFileNames:true,preserveExtension:4}},
 {name:'safe no extension',body:file('"my file"')+end,options:{safeFileNames:true,preserveExtension:4}},
 {name:'uri',body:file('"a%20b%C3%A9.txt"')+end,options:{uriDecodeFileNames:true}},
 {name:'uri bad',body:file('"a%20b%C3%A9c%zzd%41e.txt"')+end,options:{uriDecodeFileNames:true}},
 {name:'long name',body:file('"'+'ä'.repeat(300)+'"')+end},
 {name:'field then file',body:part(cd('name="_payload"'),'{"alt":"x"}')+file('"a.png"','\x00\r\n\r\x01','image/png')+end},
 {name:'other field',body:part(cd('name="images"; filename="a"'),'1')+part(cd('name="images"; filename="b"'),'2')+end},
 {name:'file as text',body:part(cd('name="file"'),'{"filename":"a"}')+end},
]
const out:any[]=[]
for(const c of cases){
  const type=c.type??b
  const raw=typeof c.body==='string'?Buffer.from(c.body):Buffer.from(c.body)
  let result:any
  try{
    const r=await processMultipartFormdata({options:c.options??{},request:new Request('http://localhost/',{method:'POST',body:raw,headers:{'content-type':type}})})
    if(r.error) result={status:r.error.status}
    else {
      const files:any={}
      for(const [k,v] of Object.entries(r.files??{})) files[k]=(Array.isArray(v)?v:[v]).map((f:any)=>({name:f.name.replace(/^tmp-.*/,'tmp'),mimetype:f.mimetype,size:f.size,data:f.data.toString('latin1')}))
      const text=(x:any)=>typeof x==='string'&&x?x:null
      result={payload:text((r.fields as any)?._payload),file:text((r.fields as any)?.file),files}
    }
  }catch(e:any){ result={status:e.status??500, message:e.status===413?e.message:undefined} }
  out.push({name:c.name,type,options:c.options??{},body:raw.toString('latin1'),result})
}
writeFileSync(new URL('multipart.json', import.meta.url), JSON.stringify(out, null, 1) + '\n')
