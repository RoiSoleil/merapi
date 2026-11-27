public class A {
    int f() {
        return 1;
        System.out.println("never");
    }
    void g() {
        while (true) {
        }
        int x = 0;
    }
    void h() {
        for (;;) {
            break;
        }
        int y = 1;
        while (false) {
            y++;
        }
    }
}
