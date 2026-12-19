/* Runtime bare-metal QEMU para o C gerado por ovsb-L. Creditos: bugsappetit. */
#include <stdint.h>
static volatile uint16_t *const vga=(volatile uint16_t*)0xb8000;
static int cx=0, cy=0;
static int32_t ovsb_ticks_v=0;
static unsigned char ovsb_mem[65536];
static int32_t ovsb_fb[160*120];
static inline void outb(uint16_t p,uint8_t v){__asm__ volatile("outb %0,%1"::"a"(v),"Nd"(p));}
static inline uint8_t inb(uint16_t p){uint8_t v;__asm__ volatile("inb %1,%0":"=a"(v):"Nd"(p));return v;}
static void serial_init(void){outb(0x3f9,0);outb(0x3fb,0x80);outb(0x3f8,1);outb(0x3f9,0);outb(0x3fb,3);outb(0x3fc,3);}
static void serial_putc(char c){while(!(inb(0x3fd)&0x20)){}outb(0x3f8,(uint8_t)c);}
static void scroll(void){for(int y=1;y<25;y++)for(int x=0;x<80;x++)vga[(y-1)*80+x]=vga[y*80+x];for(int x=0;x<80;x++)vga[24*80+x]=0x0720;cy=24;}
static void putc_raw(char c){
  serial_putc(c);
  if(c=='\r')return;
  if(c=='\n'){cx=0;if(++cy>=25)scroll();return;}
  if(c==8){if(cx>0){cx--;vga[cy*80+cx]=0x0720;}return;}
  vga[cy*80+cx]=(uint16_t)(0x0700|(uint8_t)c);
  if(++cx>=80){cx=0;if(++cy>=25)scroll();}
}
static void print_str(const char*s){while(*s)putc_raw(*s++);}
static void print_int(int32_t v){char b[16];int i=0;uint32_t u;if(v<0){putc_raw('-');u=(uint32_t)(-(v+1))+1;}else u=(uint32_t)v;if(!u){putc_raw('0');return;}while(u){b[i++]='0'+u%10;u/=10;}while(i)putc_raw(b[--i]);}
static void print_fix(int32_t v){if(v<0){putc_raw('-');v=-v;}print_int(v>>16);putc_raw('.');int32_t f=((v&0xffff)*10000)>>16;char b[5];for(int i=3;i>=0;i--){b[i]='0'+f%10;f/=10;}b[4]=0;print_str(b);}
static void print_char(int32_t v){putc_raw((char)(v&0xff));}
static const char keymap[128]={
0,27,'1','2','3','4','5','6','7','8','9','0','-','=','\b','\t',
'q','w','e','r','t','y','u','i','o','p','[',']','\n',0,'a','s',
'd','f','g','h','j','k','l',';','\'','`',0,'\\','z','x','c','v',
'b','n','m',',','.','/',0,'*',0,' ',0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0};
static int32_t read_char(void){
  for(;;){
    if(inb(0x64)&1){uint8_t sc=inb(0x60);if(sc<128&&keymap[sc]){char c=keymap[sc];putc_raw(c);return (uint8_t)c;}}
  }
}
static int32_t ticks(void){return ++ovsb_ticks_v;}
static int32_t mem_peek(int32_t a){int32_t v=0;if(a>=0&&a<65533)for(int i=0;i<4;i++)v|=((int32_t)ovsb_mem[a+i])<<(8*i);return v;}
static void mem_poke(int32_t a,int32_t v){if(a>=0&&a<65533)for(int i=0;i<4;i++)ovsb_mem[a+i]=(v>>(8*i))&0xff;}
static void fb_clear(int32_t v){for(int i=0;i<160*120;i++)ovsb_fb[i]=v;}
static void fb_set(int32_t x,int32_t y,int32_t v){if(x>=0&&x<160&&y>=0&&y<120)ovsb_fb[y*160+x]=v;}
static int32_t fb_w(void){return 160;} static int32_t fb_h(void){return 120;}
static void ovsb_exit(int32_t c){(void)c;for(;;)__asm__ volatile("cli;hlt");}
static int32_t fix_from_int(int32_t v){return v<<16;}
static int32_t fix_to_int(int32_t v){return v>>16;}
static int32_t ovsb_sat(int64_t v){return v>2147483647?2147483647:v<-2147483647-1?-2147483647-1:(int32_t)v;}
static void runtime_init(void){
  serial_init();
  for(int i=0;i<80*25;i++)vga[i]=0x0720;
  const char *m="OVSB-L QEMU bare-metal";
  for(int i=0;m[i];i++)ovsb_mem[i]=(uint8_t)m[i];
}
