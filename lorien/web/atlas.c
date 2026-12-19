// Build input only. CoreText supplies coverage and advances. No browser
// graphics context or system font files are shipped with the study.
#include <CoreText/CoreText.h>
#include <stdint.h>
#include <stdio.h>

enum { cell=64, columns=32, size=cell*columns, em=40, count=512 };
static uint8_t coverage[size*size];
static float advances[count*2];

int main(void){
    CGColorSpaceRef grey=CGColorSpaceCreateDeviceGray();
    CGContextRef c=CGBitmapContextCreate(coverage,size,size,8,size,grey,kCGImageAlphaNone);
    CGColorSpaceRelease(grey);
    if(!c) return 1;
    CGContextSetGrayFillColor(c,1,1);
    CGContextSetShouldSmoothFonts(c,false);
    CGContextSetShouldAntialias(c,true);
    // Latin, extended Latin, punctuation, arrows and replacement.
    const UniChar extra[]={0x2013,0x2014,0x2018,0x2019,0x201c,0x201d,0x2026,0x203a,0x2190,0x2192,0x2197,0x2199,0x25a1,0x2212,0x2022,0xfffd};
    for(int face=0;face<2;face++){
        CTFontRef font=CTFontCreateWithName(face?CFSTR("Menlo"):CFSTR("HelveticaNeue"),em,NULL);
        if(!font)return 2;
        for(int j=0;j<count;j++){
            UniChar ch=j<496?j:extra[j-496];
            if(ch<32||(ch>126&&ch<160))continue;
            CFStringRef text=CFStringCreateWithCharacters(NULL,&ch,1);
            CTFontRef f=CTFontCreateForString(font,text,CFRangeMake(0,1));
            CFRelease(text);
            CGGlyph glyph;
            if(!f)return 3;
            int i=j+face*count;
            if(CTFontGetGlyphsForCharacters(f,&ch,&glyph,1)){
                advances[i]=CTFontGetAdvancesForGlyphs(f,kCTFontOrientationHorizontal,&glyph,NULL,1);
                CGPoint pos=CGPointMake(i%columns*cell+8,size-i/columns*cell-46);
                CTFontDrawGlyphs(f,&glyph,&pos,1,c);
            }
            CFRelease(f);
        }
        CFRelease(font);
    }
    CGContextRelease(c);
    return fwrite(advances,1,sizeof advances,stdout)!=sizeof advances ||
           fwrite(coverage,1,sizeof coverage,stdout)!=sizeof coverage;
}
