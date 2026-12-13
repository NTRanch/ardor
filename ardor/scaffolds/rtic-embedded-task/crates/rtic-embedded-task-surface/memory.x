/* Linker memory layout for the LM3S6965 (the RTIC book's QEMU
   device class): 256 KiB flash at 0x0000_0000, 64 KiB SRAM at
   0x2000_0000. Consumed by cortex-m-rt's link.x via -Tlink.x. */
MEMORY
{
  FLASH : ORIGIN = 0x00000000, LENGTH = 256K
  RAM   : ORIGIN = 0x20000000, LENGTH = 64K
}
