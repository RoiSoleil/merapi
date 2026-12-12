import java.util.Map;
class T {
    void m(Map<Unknown,String> x) {}
    void m(String x) {}
    void t() { m(null); }
}
