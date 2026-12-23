class Concat {
    String a(String s, String x, long y) {
        s += ", " + x + y;
        return s;
    }
    String b(String s, Object x) {
        s += " (" + x;
        s += "a" + "b";
        return s;
    }
    String c(String x) {
        return x + " cannot be " + "added to " + x;
    }
    String d(String x) {
        return x + (" cannot be " + "added to ") + x;
    }
    static final String K = "k";
    String e(String x) {
        return x + "a" + K + "b" + "c";
    }
    String[] f = {""};
    void g(int i, String x) {
        f[i] += "a" + x + 1;
        f[i] += x;
        f[i] += (x + "a");
    }
    String h(String x, int n) {
        return x + ("" + n) + "a" + "b" + (x + "c" + "d") + "e" + ("f") + "g" + ("h" + n + "i") + "j" + "k";
    }
}
