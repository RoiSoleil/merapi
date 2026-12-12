import java.util.List;
class T {
    void m(List<Unknown> x) {}
    void m(String x) {}
    void t() { m(null); }
}
