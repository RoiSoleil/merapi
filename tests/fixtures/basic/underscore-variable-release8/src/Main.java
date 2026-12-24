public class Main {
    static int next(int _) {
        int a = _ + 1;
        for (int i = 0; i < 2; i++) {
            int b = _;
            a += b;
        }
        return a;
    }

    public static void main(String[] args) {
        int _ = next(3);
        System.out.println(_);
        try {
            throw new IllegalStateException("caught");
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage() + _);
        }
    }
}
