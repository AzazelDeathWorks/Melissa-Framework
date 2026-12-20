const { readFileSync, readdirSync } = require("node:fs");
// Sum PSS instead of counting shared Chromium pages more than once.
function browserMemory(){
  const nodes=[];
  for(const id of readdirSync("/proc").filter(d=>/^\d+$/.test(d))){
    try {
      const text=readFileSync("/proc/"+id+"/status","utf8");
      nodes.push({id:Number(id),parent:Number(text.match(/^PPid:\s+(\d+)/m)[1])});
    }catch{}
  }
  const family=new Set([process.pid]);
  for(let n=0;n!==family.size;){
    n=family.size;
    for(const child of nodes) if(family.has(child.parent))family.add(child.id);
  }
  family.delete(process.pid);
  let pss=0,measured=0;
  for(const id of family){
    try {
      const rollup=readFileSync("/proc/"+id+"/smaps_rollup","utf8");
      pss+=Number(rollup.match(/^Pss:\s+(\d+)/m)[1]);
      measured++;
    } catch {}
  }
  return {processes:family.size,measured,pss_kib:measured && measured===family.size?pss:null};
}

module.exports=browserMemory;
