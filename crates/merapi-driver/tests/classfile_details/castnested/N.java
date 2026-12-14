package castnested;

class N {
    Object m(boolean b, boolean c, Object x, Object y, Object z) {
        Object o = b ? (Object) (c ? x : y) : z;
        return o;
    }

    String n(boolean b, boolean c, boolean d, String x, String y, String z) {
        String s = b ? (String) (c ? (String) (d ? x : y) : z) : (String) (d ? z : x);
        return s;
    }

    int p(boolean b, boolean c, int x, int y, int z) {
        return b ? (int) (c ? x : y) : z;
    }
}
