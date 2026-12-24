extern "C" {
/* 0x476c0 : gus_address_16bit, a module of its own (zero filler on both sides), no caller found.
   Turns a GUS address into the form for 16-bit access: bits 1-17 shifted down, bank bits 18-19 kept */
int f476c0(int addr)
{
    int bank = addr;
    addr >>= 1;
    addr &= 0x1ffff;
    bank &= 0xc0000;
    return addr | bank;
}
}
