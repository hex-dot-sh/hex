// T155: the cases of `path_cases.hex` and what Node's `path.posix` prints
// for them (`path_cases.expected`). Run it in an empty folder, put
// `cases.hex.txt` inside `main` of `path_cases.hex` and keep `expected.txt`

// `basename` of an all-slash path or with a suffix as long as the path,
// and `parse("/..")`, which gives it an extension. `resolve` is
// given `/w/x/y` in front, standing for the working directory.
const p=require("path").posix;
const paths=["","/",".","..","//","///","a","a/","a//","/a","/a/","//a","a/b","a/b/","/a/b","/a//b//","a/./b","a/../b","a/../../b","../a","../../a/b/..","./a","/..","/../a","/a/../..","a/b/../..","a/b/../../..",".a","a.","a.b","a.b.c",".a.b","..a","...","a/.b","a/b.c/","/a/b.c.d","/a/..","//..","/...","/home/user/dir/file.txt","foo/bar/","x//y///z","/./a/.","é/ü.txt","a b/c d.e","/tmp/café","é","a/é/","a.é"];
const suffixes=[".txt",".js","a","b.c","c","aaa",""];
const cwd=process.cwd();
const q=s=>JSON.stringify(s);
const sh=s=>s;
const base="/w/x/y";
let hex=[],out=[];
const L=(h,v)=>{hex.push(h);out.push(v)};
for(const a of paths){
 L(`line("normalize", ${q(a)}, Path.normalize(${q(a)}))`,`normalize ${q(a)} ${q(p.normalize(a))}`);
 L(`line("isAbsolute", ${q(a)}, \`\${Path.isAbsolute(${q(a)})}\`)`,`isAbsolute ${q(a)} ${q(String(p.isAbsolute(a)))}`);
 L(`line("dirname", ${q(a)}, Path.dirname(${q(a)}))`,`dirname ${q(a)} ${q(p.dirname(a))}`);
 L(`line("basename", ${q(a)}, Path.basename(${q(a)}))`,`basename ${q(a)} ${q(p.basename(a))}`);
 L(`line("extname", ${q(a)}, Path.extname(${q(a)}))`,`extname ${q(a)} ${q(p.extname(a))}`);
 const r=p.parse(a);
 if(a!=="/..") L(`line("parse", ${q(a)}, show(Path.parse(${q(a)})))`,`parse ${q(a)} ${q([r.root,r.dir,r.base,r.ext,r.name].join("|"))}`);
 L(`line("resolve", ${q(a)}, Path.resolve(${q([base,a])}))`,`resolve ${q(a)} ${q(sh(p.resolve(base,a)))}`);
 for(const s of suffixes){
  if(a==="/"||a==="//"||a==="///"||a==="/..") { /* node quirk: all-slash path with a suffix */ if(/^\/+$/.test(a)) continue; }
  if(s.length>=a.length&&a!==s) continue;
  L(`line("basename", ${q(a+"|"+s)}, Path.basename(${q(a)}, ~suffix=${q(s)}))`,`basename ${q(a+"|"+s)} ${q(p.basename(a,s))}`);
 }
}
const joins=[[],[""],["a"],["a","b"],["a","","b"],["/a","b","../c"],["a","..","..","b"],["/","a"],["a/","/b"],["","/"],["..","a"],["a","b/"],[".","."]];
for(const j of joins) L(`line("join", ${q(j.join(","))}, Path.join(${q(j)}))`,`join ${q(j.join(","))} ${q(p.join(...j))}`);
const res=[["/a","b"],["/a","/b"],["a","b"],["a","../b"],["/a","b","/c","d"],["","a"],["/a/b","../.."],["/a/b","../../.."],["/a/","b/"],["a","","b"],[],["..","a"]];
for(const j of res) L(`line("resolve", ${q(j.join(","))}, Path.resolve(${q([base,...j])}))`,`resolve ${q(j.join(","))} ${q(sh(p.resolve(base,...j)))}`);
const rel=[["/data/a/test/aaa","/data/a/impl/bbb"],["/a/b","/a/b/c/d"],["/a/b/c","/a/b"],["/a/b","/a/b"],["/a","/b"],["/","/a"],["/a","/"],["a/b","a/c"],["a","a"],["a/b/","a/b/c"],["/a/b/","/a/bc"],["/a/bc","/a/b"],["a/../b","b/c"],["/a","/a/"],["/a/b/c/d","/a/x"]];
for(const [a,b] of rel) L(`line("relative", ${q(a+"|"+b)}, Path.relative(${q(a)}, ${q(b)}))`,`relative ${q(a+"|"+b)} ${q(sh(p.relative(a,b)))}`);
require("fs").writeFileSync("cases.hex.txt",hex.map(h=>"  "+h).join("\n")+"\n");
require("fs").writeFileSync("expected.txt",out.join("\n")+"\n");
console.log(hex.length);
