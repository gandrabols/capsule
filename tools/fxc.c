#include <windows.h>
#include <d3dcommon.h>
#include <stdio.h>
#include <stdlib.h>
typedef HRESULT (WINAPI*F)(LPCVOID,SIZE_T,LPCSTR,const void*,void*,LPCSTR,LPCSTR,UINT,UINT,ID3DBlob**,ID3DBlob**);
int main(int c,char**v){ // dll src entry profile out
 HMODULE m=LoadLibraryA(v[1]); if(!m){printf("no dll %lu\n",GetLastError());return 1;}
 F f=(F)GetProcAddress(m,"D3DCompile"); FILE*i=fopen(v[2],"rb"); char*b=malloc(1<<20); size_t n=fread(b,1,1<<20,i);
 ID3DBlob*o=0,*e=0; HRESULT h=f(b,n,"g",0,0,v[3],v[4],1<<15,0,&o,&e);
 if(e)printf("%s\n",(char*)e->lpVtbl->GetBufferPointer(e)); if(h<0){printf("fail %lx\n",h);return 1;}
 FILE*w=fopen(v[5],"wb"); fwrite(o->lpVtbl->GetBufferPointer(o),1,o->lpVtbl->GetBufferSize(o),w); fclose(w); printf("%s ok %d\n",v[3],(int)o->lpVtbl->GetBufferSize(o)); return 0;}
