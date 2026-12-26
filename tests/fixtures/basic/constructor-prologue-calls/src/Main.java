public class Main {
    final int sum;

    static void check(int value) {
        System.out.println("check " + value);
    }

    Main(int value) {
        check(value);
        new Object();
        this(value, 1);
    }

    Main(int left, int right) {
        sum = left + right;
    }

    Main(String text) {
        System.out.println(text);
        int length = text.length();
        this(length);
    }

    public static void main(String[] args) {
        System.out.println(new Main("abc").sum);
    }
}
