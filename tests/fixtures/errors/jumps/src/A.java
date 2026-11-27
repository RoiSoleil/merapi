public class A {
    void m() {
        break;
        continue;
    }
    void n() {
        lbl: {
            continue lbl;
        }
        while (true) {
            break nowhere;
        }
    }
}
