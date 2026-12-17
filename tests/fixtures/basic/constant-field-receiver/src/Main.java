public class Main {
    final int value = 7;
    static final int shared = 11;
    static int calls;

    static Main next(Main receiver) {
        calls++;
        return receiver;
    }

    int sum() {
        return this.value + this.shared;
    }

    public static void main(String[] args) {
        Main m = new Main();
        System.out.println(m.sum());
        System.out.println(next(m).value + 1);
        System.out.println(next(null).shared + 1);
        try {
            if (next(null).value == 7) {
                throw new AssertionError();
            }
        } catch (NullPointerException expected) {
            System.out.println(calls);
        }
    }
}
