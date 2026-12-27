/* Runs the front end of the original program (machine code) headless, driven by a script; dumps every displayed frame.
   orig IMG GAMEDIR OVERLAY SCRIPT OUT.frames OUT.log [entry] */
#include <unicorn/unicorn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <dirent.h>
#include <unistd.h>
#define D 0x400000
#define STACK 0x7f0000
static uc_engine*u; static uint8_t *lowm,*him; static uint8_t vram[4][65536],latch[4],mapmask=15,gcidx,gcmode,seqidx,dacidx,daccnt,dac[768],crtidx;
static FILE*out,*lg; static char*gdir,*odir; static long frame; static int running=1;
static uint8_t*M(uint32_t a){return a>=0x60000?him+(a-0x60000):lowm+a;}   /* a = address as documented */
#define W(a) (*(uint16_t*)M(a))
#define DW(a) (*(uint32_t*)M(a))
static uint32_t reg(int r){uint32_t v=0;uc_reg_read(u,r,&v);return v;} static void sreg(int r,uint32_t v){uc_reg_write(u,r,&v);}
/* script */
typedef struct{char c;int n;uint32_t a[64],v[64];}Cmd; static Cmd sc[100000]; static int nsc,isc; static int waitf; static uint32_t bios[64]; static int nb;
typedef struct{int n;uint32_t a[64],v[64];}Race; static Race races[1000]; static int nr,ir;
static void load(const char*f){FILE*h=fopen(f,"r");char l[4096];while(fgets(l,4096,h)){char*p=strtok(l," \n");if(!p||*p=='#')continue;Cmd c={0};c.c=*p;while((p=strtok(0," \n"))){char*q=strchr(p,'=');if(q){c.a[c.n]=strtoul(p,0,16);c.v[c.n]=strtoul(q+1,0,0);}else c.a[c.n]=strtoul(p,0,c.c=='f'?10:16);c.n++;}
  if(c.c=='r'){Race*r=&races[nr++];r->n=c.n;memcpy(r->a,c.a,sizeof c.a);memcpy(r->v,c.v,sizeof c.v);}else sc[nsc++]=c;}fclose(h);}
static void script(){ if(waitf>0){waitf--; if(waitf>0)return;} while(isc<nsc){Cmd*c=&sc[isc++];switch(c->c){case 'f':waitf=c->a[0];if(waitf>0)return;break;case 'd':*M(0x17eee0+c->a[0])=1;break;case 'u':*M(0x17eee0+c->a[0])=0;break;case 'b':bios[nb++]=(c->a[0]<<8)|c->a[1];break;case 'p':for(int i=0;i<c->n;i++)W(c->a[i])=c->v[i];break;case 'q':running=0;uc_emu_stop(u);return;}} running=0;uc_emu_stop(u);}
static uint8_t prev[768+320*240];static int ph=-1;
static void isr(){ if(!running)return;
  if(W(0x80d07)<16){W(0x80d07)++;for(int i=0;i<768;i++){int8_t al=*M(0x80705+i)+4;int8_t t=*M(0x80a05+i);if(al>=t)al=t;*M(0x80705+i)=al;}W(0x984da)=0;}
  DW(0x65cb8)++; uint32_t start=W(0x65d1c); DW(0x162a44)++;
  if(W(0x984da)<0x100){int s=W(0x984da),n=0x100-s;W(0x984da)=0x100;if(W(0x82d21)==1){n=16;W(0x82d21)=0;}for(int i=0;i<n*3;i++)dac[s*3+i]=*M(0x80705+s*3+i);}
  W(0x806a6)+=0; { extern uint32_t race_tick; W(race_tick)++; }
  int h=DW(0x65cb0); if(h>240)h=240; static uint8_t cur[768+320*240]; memcpy(cur,dac,768); for(int y=0;y<h;y++)for(int x=0;x<320;x++)cur[768+y*320+x]=vram[x&3][(start+y*80+(x>>2))&0xffff];
  int sz=768+h*320; if(h==ph&&!memcmp(cur,prev,sz))fputc(0,out);else{fputc(1,out);uint16_t hh=h;fwrite(&hh,2,1,out);fwrite(cur,sz,1,out);memcpy(prev,cur,sz);ph=h;}
  frame++; script(); }
uint32_t race_tick=0x82cc5;
static uint64_t vr(uc_engine*e,uint64_t o,unsigned s,void*d){uint32_t r=0;for(unsigned i=0;i<s;i++){uint32_t a=(o+i)&0xffff;for(int p=0;p<4;p++)latch[p]=vram[p][a];r|=latch[0]<<(8*i);}return r;}
static void vw(uc_engine*e,uint64_t o,unsigned s,uint64_t v,void*d){for(unsigned i=0;i<s;i++){uint32_t a=(o+i)&0xffff;uint8_t b=v>>(8*i);for(int p=0;p<4;p++)if(mapmask>>p&1)vram[p][a]=(gcmode&3)==1?latch[p]:b;}}
static uint8_t*vgam;static void vmem(uc_engine*e,uc_mem_type t,uint64_t a,int s,int64_t v,void*d){uint32_t o=a-0xa0000;if(t==UC_MEM_WRITE)vw(e,o,s,v,d);else{uint32_t r=vr(e,o,s,d);memcpy(vgam+o,&r,s);}}
static uint32_t in(uc_engine*e,uint32_t p,int s,void*d){switch(p){case 0x3cf:return gcidx==5?gcmode:0;case 0x3da:{static int t;t^=8;return t;}case 0x201:return 0xff;}return 0;}
static void o1(uint32_t p,uint8_t v){switch(p){case 0x3c4:seqidx=v;break;case 0x3c5:if(seqidx==2)mapmask=v&15;break;case 0x3ce:gcidx=v;break;case 0x3cf:if(gcidx==5)gcmode=v;break;case 0x3c8:dacidx=v;daccnt=0;break;case 0x3c9:dac[dacidx*3+daccnt]=v&63;if(++daccnt==3){daccnt=0;dacidx++;}break;}}
static void outp(uc_engine*e,uint32_t p,int s,uint32_t v,void*d){for(int i=0;i<s;i++)o1(p+i,v>>(8*i));}
/* files */
static FILE*fh[32];static char fn[32][300];
static int resolve(const char*dir,const char*name,char*o){strcpy(o,dir);char b[300];strcpy(b,name);char*p=strtok(b,"\\/");while(p){DIR*d=opendir(o);if(!d)return 0;struct dirent*e;int ok=0;while((e=readdir(d)))if(!strcasecmp(e->d_name,p)){strcat(o,"/");strcat(o,e->d_name);ok=1;break;}closedir(d);if(!ok)return 0;p=strtok(0,"\\/");}return 1;}
static void flat(const char*n,char*o){sprintf(o,"%s/",odir);char*p=o+strlen(o);for(;*n;n++)*p++=(*n=='\\'||*n=='/')?'_':(*n>='A'&&*n<='Z'?*n+32:*n);*p=0;}
static void cf(int c){uint32_t f=reg(UC_X86_REG_EFLAGS);f=(f&~1)|c;sreg(UC_X86_REG_EFLAGS,f);}
static void rdname(uint32_t a,char*b){for(int i=0;i<200;i++){uc_mem_read(u,a+i,b+i,1);if(!b[i])break;}if(b[1]==':')memmove(b,b+2,strlen(b)-1);while(*b=='\\')memmove(b,b+1,strlen(b));}
static void intr(uc_engine*e,uint32_t n,void*d){uint32_t ax=reg(UC_X86_REG_EAX),bx=reg(UC_X86_REG_EBX),cx=reg(UC_X86_REG_ECX),dx=reg(UC_X86_REG_EDX);int ah=ax>>8&255;char nm[300],p[700];
 if(n==0x21){if((ah==0x3e||ah==0x3f||ah==0x40||ah==0x42)&&!fh[bx&31]){fprintf(lg,"%ld bad handle %x fn %x eip %x\n",frame,bx,ah,reg(UC_X86_REG_EIP));cf(1);sreg(UC_X86_REG_EAX,6);return;}switch(ah){case 0x3d:case 0x3c:{rdname(dx,nm);flat(nm,p);FILE*f=0;if(ah==0x3c){f=fopen(p,"wb+");}else{f=fopen(p,(ax&3)?"rb+":"rb");if(!f){char q[700];if(resolve(gdir,nm,q)){if(ax&3){FILE*s=fopen(q,"rb"),*t=fopen(p,"wb");int c;while((c=fgetc(s))!=EOF)fputc(c,t);fclose(s);fclose(t);f=fopen(p,"rb+");}else f=fopen(q,"rb");}}}
   if(!f){fprintf(lg,"%ld nofile %s\n",frame,nm);sreg(UC_X86_REG_EAX,2);cf(1);return;}for(int i=5;i<32;i++)if(!fh[i]){fh[i]=f;strcpy(fn[i],nm);if(ah==0x3c||(ax&3))fprintf(lg,"%ld write %s\n",frame,nm);sreg(UC_X86_REG_EAX,i);cf(0);return;}break;}
  case 0x3e:if(fh[bx&31]){fclose(fh[bx&31]);fh[bx&31]=0;}cf(0);return;
  case 0x3f:{uint8_t*b=malloc(cx+1);int r=fread(b,1,cx,fh[bx&31]);uc_mem_write(u,dx,b,r);free(b);sreg(UC_X86_REG_EAX,r);cf(0);return;}
  case 0x40:{uint8_t*b=malloc(cx+1);uc_mem_read(u,dx,b,cx);int r=fwrite(b,1,cx,fh[bx&31]);free(b);sreg(UC_X86_REG_EAX,r);cf(0);return;}
  case 0x42:{fseek(fh[bx&31],(int)((cx&0xffff)<<16|(dx&0xffff)),(ax&255)==2?SEEK_END:(ax&255)==1?SEEK_CUR:SEEK_SET);uint32_t r=ftell(fh[bx&31]);sreg(UC_X86_REG_EAX,r&0xffff);sreg(UC_X86_REG_EDX,r>>16);cf(0);return;}
  case 0x41:rdname(dx,nm);flat(nm,p);unlink(p);fprintf(lg,"%ld delete %s\n",frame,nm);cf(0);return;}
  fprintf(lg,"%ld int21 %04x\n",frame,ax&0xffff);cf(1);return;}
 if(n==0x16){uint32_t f=reg(UC_X86_REG_EFLAGS);if(ah==1){f=nb?f&~0x40:f|0x40;if(nb)sreg(UC_X86_REG_EAX,(ax&~0xffff)|bios[0]);sreg(UC_X86_REG_EFLAGS,f);}else if(nb){sreg(UC_X86_REG_EAX,(ax&~0xffff)|bios[0]);memmove(bios,bios+1,--nb*4);}return;}
 if(n==0x1a){sreg(UC_X86_REG_EDX,0x1234);sreg(UC_X86_REG_ECX,0x5678);return;}
 if(n==0x33){sreg(UC_X86_REG_EAX,0);return;} if(n==0x10)return;
 fprintf(lg,"%ld int %x eip %x\n",frame,n,reg(UC_X86_REG_EIP));running=0;uc_emu_stop(u);}
static void hc(uint64_t a,uc_cb_hookcode_t f){uc_hook h;uc_err e=uc_hook_add(u,&h,UC_HOOK_CODE,f,(void*)(uintptr_t)a,a,a);if(e){printf("hook %s\n",uc_strerror(e));exit(1);}}
static void onwait(uc_engine*e,uint64_t a,uint32_t s,void*d){isr();}
static void ret(){uint32_t sp=reg(UC_X86_REG_ESP),r;uc_mem_read(u,sp,&r,4);sreg(UC_X86_REG_ESP,sp+4);sreg(UC_X86_REG_EIP,r);}
static void skip(uc_engine*e,uint64_t a,uint32_t s,void*d){ret();}
static void music(uc_engine*e,uint64_t a,uint32_t s,void*d){int m=reg(UC_X86_REG_EAX)&255;if(m==0x82)DW(0x82cf1)=DW(0x162a44);fprintf(lg,"%ld music %02x\n",frame,m);ret();}
static void sfx(uc_engine*e,uint64_t a,uint32_t s,void*d){fprintf(lg,"%ld sfx %02x\n",frame,reg(UC_X86_REG_EAX)&255);ret();}
static void stop(uc_engine*e,uint64_t a,uint32_t s,void*d){W(0x8170d)=0;fprintf(lg,"%ld stop\n",frame);ret();}
static void sample(uc_engine*e,uint64_t a,uint32_t s,void*d){fprintf(lg,"%ld sample %d %d %d\n",frame,DW(0x65d40),DW(0x65d44),DW(0x65d48));ret();}
static uint32_t rsp;
static void racein(uc_engine*e,uint64_t a,uint32_t s,void*d){rsp=reg(UC_X86_REG_ESP);fprintf(lg,"%ld race track=%d players=%d entrants=%d league=%d vs=%d tt=%d laps=%d early=%d wait=%d team=%d level=%d drivers=%d,%d,%d,%d cpu=%x w=%d h=%d demo=%d turn=%d ghost=%d\n",frame,W(0x8162f),W(0x8166b),W(0x82783),W(0x82789),W(0x81715),W(0x81711),W(0x82b03),W(0x82c65),W(0x82c71),W(0x8164b),W(0x816d9),W(0x82737),W(0x82739),W(0x8273b),W(0x8273d),DW(0x816cf)?DW(0x816cf)-D:0,W(0x82cc9),W(0x82ccb),W(0x82bf5),W(0x82aff),W(0x8172d));}
static void bonusin(uc_engine*e,uint64_t a,uint32_t s,void*d){rsp=reg(UC_X86_REG_ESP);fprintf(lg,"%ld bonus track=%d level=%d\n",frame,W(0x8162f),W(0x82c41));}
static uint32_t lastrace;
static void raceset(uc_engine*e,uint64_t a,uint32_t s,void*d){ /* skip the race itself */
 memset(M(0x80705),0,768); W(0x984da)=0; memset(dac,0,768);
  /* race_setup clears */ for(int i=0;i<4;i++)W(0x8106d+2*i)=0; W(0x8162d)=0; W(0x816f5)=0; W(0x8161b)=0;W(0x81649)=0; W(0x82c51)=0; W(0x80fe3)=0;W(0x80fe5)=2;W(0x80fe7)=4;W(0x80fe9)=6; W(0x82c1d)=1; DW(0x806c4)=0xe7190345;
  { int n=W(0x8166b); int v=n==4?6:4; if(n>=3)for(int i=0;i<n;i++)W(0x80d0b+2*i)=v; W(0x80d09)=4; DW(0x815f1)=0;W(0x815f5)=0;*M(0x81609)=9;*M(0x8160a)=5;*M(0x8160b)=*M(0x8160c)=*M(0x8160d)=9; for(int i=0;i<0x1ff;i++)W(0x81b3b+2*i)=0xffff;}
 ret();}
int bonusflag;static uint32_t LIVES=0x82781;
static void outcome(){bonusflag=0;
  if(ir<nr){Race*q=&races[ir++];for(int i=0;i<q->n;i++){if(q->a[i]>=0x2000000){extern int bonusflag;bonusflag=1;}else if(q->a[i]>=0x1000000)*M(q->a[i]&0xffffff)=q->v[i];else W(q->a[i])=q->v[i];}} else fprintf(lg,"%ld no race outcome left\n",frame);
}
static void raceend(uc_engine*e,uint64_t a,uint32_t s,void*d){outcome();ret();}
static void bonusend(uc_engine*e,uint64_t a,uint32_t s,void*d){outcome();if(bonusflag)W(LIVES)++;sreg(UC_X86_REG_ESP,rsp);ret();}
static void trace(uc_engine*e,uint64_t a,uint32_t s,void*d){{uint32_t q[4];uc_mem_read(u,reg(UC_X86_REG_ESP),q,16);fprintf(lg,"[%x %x %x %x]",q[0],q[1],q[2],q[3]);}fprintf(lg,"%ld at %x esp %x eax %x ebx %x ecx %x\n",frame,(uint32_t)a,reg(UC_X86_REG_ESP),reg(UC_X86_REG_EAX),reg(UC_X86_REG_EBX),reg(UC_X86_REG_ECX));fflush(lg);}
static bool bad(uc_engine*e,uc_mem_type t,uint64_t a,int s,int64_t v,void*d){fprintf(lg,"%ld bad access %x at eip %x esp %x\n",frame,(uint32_t)a,reg(UC_X86_REG_EIP),reg(UC_X86_REG_ESP));fflush(lg);return false;}
static uint32_t ring[64];static int rp;static void all(uc_engine*e,uint64_t a,uint32_t s,void*d){ring[rp++&63]=a;if(a<0x10000){running=0;uc_emu_stop(u);}}
int main(int c,char**v){gdir=v[2];odir=v[3];load(v[4]);out=fopen(v[5],"wb");lg=fopen(v[6],"w");setvbuf(lg,0,_IOLBF,4096);uint32_t entry=c>7?strtoul(v[7],0,16):0x1033f;
 uc_open(UC_ARCH_X86,UC_MODE_32,&u);posix_memalign((void**)&lowm,65536,0xa0000);posix_memalign((void**)&him,65536,0x400000);memset(lowm,0,0xa0000);memset(him,0,0x400000);FILE*f=fopen(v[1],"rb");static uint8_t im[0x80000];int n=fread(im,1,sizeof im,f);memcpy(lowm+0x10000,im,0x50000);memcpy(him,im+0x50000,n-0x50000);
 uc_mem_map_ptr(u,0,0xa0000,UC_PROT_ALL,lowm);posix_memalign((void**)&vgam,65536,0x10000);uc_mem_map_ptr(u,0xa0000,0x10000,UC_PROT_ALL,vgam);uc_hook vh;uc_hook_add(u,&vh,UC_HOOK_MEM_READ|UC_HOOK_MEM_WRITE,vmem,0,0xa0000,0xaffff);uc_mem_map_ptr(u,0x460000,0x3a0000,UC_PROT_ALL,him);
 /* him covers documented 0x60000.. ; pools and stack in its tail */
 DW(0x7f674)=0x650000;DW(0x7f678)=0x6c0000;DW(0x7f67c)=0x6c0000+0x6d44;W(0x65d30)=1;*M(0x80688)='D';DW(0x17efac)=1;DW(0x17efcc)=1;DW(0x17efa0)=1;
 uc_hook h;uc_hook_add(u,&h,UC_HOOK_INTR,intr,0,1,0);uc_hook_add(u,&h,UC_HOOK_INSN,in,0,1,0,UC_X86_INS_IN);uc_hook_add(u,&h,UC_HOOK_INSN,outp,0,1,0,UC_X86_INS_OUT);uc_hook_add(u,&h,UC_HOOK_MEM_INVALID,bad,0,1,0);
 uint32_t waits[]={0x10575,0x157a2,0x10407,0x1accb,0x1adc6,0x1f794,0x13e55,0x14a10};for(int i=0;i<8;i++)hc(waits[i],onwait);
 uint32_t sk[]={0x2fdac,0x2fe40,0x2fed4,0x30874,0x30ad0,0x30b04,0x2fd54,0x1057f,0x10054,0x10044};for(int i=0;i<10;i++)hc(sk[i],skip);
 hc(0x19a43,music);hc(0x19954,sfx);hc(0x19ab7,stop);hc(0x2ff2c,sample);hc(0x13da8,racein);hc(0x149d0,bonusin);hc(0x18200,raceset);hc(0x13e6c,raceend);hc(0x14a32,bonusend);hc(0x10328,trace);
 for(int i=8;i<c;i++){char*q=strchr(v[i],'=');if(*v[i]=='-')hc(strtoul(v[i]+1,0,16),skip);else if(*v[i]=='@')hc(strtoul(v[i]+1,0,16),trace);else if(*v[i]=='%')DW(strtoul(v[i]+1,0,16))=strtoul(q+1,0,0);else W(strtoul(v[i],0,16))=strtoul(q+1,0,0);}
 if(getenv("TR")){uc_hook z;uc_hook_add(u,&z,UC_HOOK_CODE,all,0,1,0);}
 {uint64_t g[3]={0,0x00cf9a000000ffffULL,0x00cf92000000ffffULL};memcpy(lowm+0x1000,g,24);uc_x86_mmr m={0,0x1000,23,0};uc_reg_write(u,UC_X86_REG_GDTR,&m);sreg(UC_X86_REG_CS,8);sreg(UC_X86_REG_SS,16);sreg(UC_X86_REG_DS,16);sreg(UC_X86_REG_ES,16);}
 script(); uint32_t sp=STACK;uint32_t stopa=0x9fff0;sreg(UC_X86_REG_ESP,sp);uc_mem_write(u,sp,&stopa,4);
 uc_err e=uc_emu_start(u,entry,stopa,0,0);fprintf(lg,"%ld end %s eip %x\n",frame,uc_strerror(e),reg(UC_X86_REG_EIP));{uint32_t q[4];uint32_t s0=reg(UC_X86_REG_ESP);uc_mem_read(u,s0-8,q,16);printf("frames %ld %s esp %x [%x %x %x %x] ds %x es %x ss %x cs %x\n",frame,uc_strerror(e),s0,q[0],q[1],q[2],q[3],reg(UC_X86_REG_DS),reg(UC_X86_REG_ES),reg(UC_X86_REG_SS),reg(UC_X86_REG_CS));}if(getenv("TR"))for(int i=0;i<64;i++)printf("%x ",ring[(rp+i)&63]);fclose(out);fclose(lg);return 0;}
