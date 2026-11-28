class Shifts {
    int shifts(int a, long b, int i, long l) {
        int x = a << 32;
        int y = a >> -33;
        long z = b << 64;
        long w = b >>> 63;
        x <<= 40;
        i <<= l;
        int v = a << 31;
        long u = b >> -63;
        return x + y + (int) z + (int) w + v + (int) u;
    }

    @SuppressWarnings("lossy-conversions")
    int suppressed(int a) {
        return a << 33;
    }
}
