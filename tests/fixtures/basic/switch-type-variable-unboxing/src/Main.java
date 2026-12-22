public class Main {
    static <X extends Integer> Object single(int n, X x) {
        var v = switch (n) {
            case 0 -> x;
            default -> 3;
        };
        return v;
    }

    static <X extends Integer, Y extends X> Object widened(int n, Y y) {
        var v = switch (n) {
            case 0 -> y;
            default -> 3L;
        };
        return v;
    }

    public static void main(String[] args) {
        System.out.println(single(0, 7) + " " + single(1, 7));
        System.out.println(widened(0, 7).getClass() + " " + widened(1, 7).getClass());
        try {
            System.out.println(single(0, null));
        } catch (NullPointerException e) {
            System.out.println("NullPointerException");
        }
    }
}
