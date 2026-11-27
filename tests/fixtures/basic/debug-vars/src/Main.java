public class Main {
    static int f(int a, long b, String c) {
        int local = a + c.length();
        long wide = b * 2;
        double dd;
        if (local > 1) {
            dd = 1.5;
        } else {
            dd = 2.5;
        }
        for (int i = 0; i < 2; i++) {
            local += i;
        }
        return (int) (local + wide + dd);
    }
    public static void main(String[] args) {
        System.out.println(f(1, 2L, "abc"));
    }
}
