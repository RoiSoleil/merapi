import java.io.Serializable;
interface Ser2 extends Serializable {
    void run();
}
class SerSwitch {
    void m(int x) {
        Object o = switch (x) {
            case 1 -> {
                Ser2 r = () -> System.out.println(x);
                yield r;
            }
            default -> (Ser2) (() -> {});
        };
    }
}
