public class P {
    class I { }
    String f = this.new I();
    void m(P p) {
        String a = p.new I();
        a = p.new I();
        take(p.new I());
    }
    void take(String s) { }
    String r(P p) { return p.new I(); }
}
