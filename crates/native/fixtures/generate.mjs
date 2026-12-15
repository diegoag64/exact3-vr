// Generate the original tin, label and slotted rail fixture, in metres.
import {deflateSync,crc32} from 'node:zlib';
import {writeFileSync} from 'node:fs';
import {join} from 'node:path';
const into=(name,b)=>writeFileSync(join(import.meta.dir,name),b);
const u=(x,little=false)=>{const b=Buffer.alloc(4);b[little?"writeUInt32LE":"writeUInt32BE"](x>>>0);return b};
function png(name,pixel) {
 const bytes=[];
 for(let y=0;y<256;y++){bytes.push(0);for(let x=0;x<256;x++)bytes.push(...pixel(x,y))}
 const chunk=(id,...data)=>{let body=Buffer.concat([Buffer.from(id),...data]);return Buffer.concat([u(body.length-4),body,u(crc32(body))])};
 into(name,Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),chunk('IHDR',u(256),u(256),Buffer.from([8,6,0,0,0])),chunk('IDAT',deflateSync(Buffer.from(bytes))),chunk('IEND')]));
}
const cream=[255,238,179,255],red=[198,51,24,255],teal=[0,86,91,255];
png("label.png",(x,y)=>{
 const a=(x-128)/43,b=(y-128)/66;
 if(Math.abs(y-128)>104)return teal;
 if(Math.abs(y-128)>96||Math.abs(y-128)<85&&Math.abs(y-128)>80)return cream;
 if(a*a+b*b<1)return (a*a+b*b>.8||Math.hypot(a,b+.13)<.32||Math.abs(a)<.09&&b<.5)?teal:cream;
 return ((x+y)>>4)%2?red:[232,83,33,255]
});
png("rail.png",(x,y)=>Math.hypot(x%32-16,y%64-32)<10?[0,0,0,0]:cream);
const data=[],views=[],accessors=[],parts=[];
function add(array,type,n){
 const buffer=Buffer.from(array.buffer),offset=data.reduce((n,b)=>n+b.length,0);
 views.push({buffer:0,byteOffset:offset,byteLength:buffer.length});
 data.push(buffer,Buffer.alloc((4-buffer.length%4)%4));
 accessors.push({bufferView:views.length-1,componentType:array instanceof Float32Array?5126:5123,count:array.length/n,type});
 return accessors.length-1
}
function mesh(material,draw){
 const pos=[],norm=[],uv=[],indices=[];
 draw((p,n,t)=>{pos.push(...p);norm.push(...n);uv.push(...t);return pos.length/3-1},(...a)=>indices.push(...a));
 parts.push({attributes:{POSITION:add(new Float32Array(pos),'VEC3',3),NORMAL:add(new Float32Array(norm),'VEC3',3),TEXCOORD_0:add(new Float32Array(uv),'VEC2',2)},indices:add(new Uint16Array(indices),'SCALAR',1),material});
}
function cylinder(mat,r,lo,hi){
 mesh(mat,(v,i)=>{
 for(let j=0;j<=48;j++){
 const f=j/48,a=(f-.5)*Math.PI*2,x=Math.sin(a),z=Math.cos(a);
 const k=v([r*x,lo,r*z],[x,0,z],[f,1]);v([r*x,hi,r*z],[x,0,z],[f,0]);
 if(j)i(k-2,k,k+1,k-2,k+1,k-1)
 }
 const c=v([0,hi,0],[0,1,0],[.5,.5]);
 for(let j=0;j<=48;j++){
 const a=j*Math.PI/24,x=Math.sin(a),z=Math.cos(a);
 const k=v([r*x,hi,r*z],[0,1,0],[.5+.5*x,.5+.5*z]);if(j)i(c,k-1,k)
 }
 });
}
cylinder(0,.087,.006,.217);cylinder(1,.091,.217,.231);cylinder(1,.09,0,.006);
mesh(2,(v,i)=>{
 for(const [x,y] of [[-1,0],[1,0],[1,1],[-1,1]]) v([x*.105,.231+y*.08,0],[0,0,1],[(x+1)/2,1-y]);
 i(0,1,2,0,2,3)
});
const bin=Buffer.concat(data);
const doc={asset:{version:"2.0"},scene:0,scenes:[{nodes:[0]}],nodes:[{mesh:0}],meshes:[{primitives:parts}],buffers:[{byteLength:bin.length}],bufferViews:views,accessors,images:[{uri:"label.png"},{uri:"rail.png"}],textures:[{source:0},{source:1}],materials:[
{pbrMetallicRoughness:{baseColorTexture:{index:0},metallicFactor:0,roughnessFactor:.7}},
{pbrMetallicRoughness:{baseColorFactor:[.72,.69,.56,1],metallicFactor:.65,roughnessFactor:.35}},
{pbrMetallicRoughness:{baseColorTexture:{index:1},metallicFactor:0},alphaMode:"MASK",alphaCutoff:.5,doubleSided:true}]};
let str=JSON.stringify(doc);while(str.length%4)str+=" ";
into("tin.glb",Buffer.concat([Buffer.from("glTF"),u(2,true),u(28+str.length+bin.length,true),u(str.length,true),Buffer.from("JSON"+str),u(bin.length,true),Buffer.from("BIN\0"),bin]));
