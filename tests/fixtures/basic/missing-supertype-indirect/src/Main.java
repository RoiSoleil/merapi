import l.*;

public class Main {
    static int old(Object o) {
        switch (o) {
            case Y y:
                return 1;
            default:
                return 2;
        }
    }

    static void arrow(Object o) {
        switch (o) {
            case YI y -> System.out.println("YI");
            default -> System.out.println("other");
        }
    }

    public static void main(String[] args) {
        System.out.println("compiled");
    }
}
