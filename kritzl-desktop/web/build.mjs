import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'../..');
const commands=[
 ['cargo',['build','--locked','--release','-p','kritzl-desktop','--lib','--target','wasm32-unknown-unknown']],
 ['wasm-bindgen',[path.join(root,'target/wasm32-unknown-unknown/release/kritzl_ui.wasm'),'--target','web','--out-dir',path.join(root,'kritzl-desktop/web/pkg'),'--out-name','kritzl_ui']]
];
for(const [command,args] of commands){const result=spawnSync(command,args,{cwd:root,stdio:'inherit',env:{...process.env,CARGO_INCREMENTAL:'0'}});if(result.error)throw result.error;if(result.status!==0)process.exit(result.status??1);}
