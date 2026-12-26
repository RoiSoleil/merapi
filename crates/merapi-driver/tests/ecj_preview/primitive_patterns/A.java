record R(int a, long b, Object c) { }

class A {
    int m(Object o, Long l, boolean b, double d, int i) {
        if (o instanceof int j) return j;
        if (i instanceof byte k) return k;
        if (i instanceof int k) return k;
        if (o instanceof int) return 2;
        if (o instanceof R(long x, long y, int z)) return z;
        if (o instanceof R(var x, var y, var z)) return x;
        switch (l) { case 1L, 2L: break; case long z: hashCode(); }
        switch (b) { case true: break; case false: break; }
        switch (d) { case 1.0: break; default: }
        return switch (i) { case byte c -> c; case int e -> e; };
    }
}
