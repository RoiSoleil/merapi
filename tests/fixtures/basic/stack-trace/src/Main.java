public class Main {
    static int divide(int a, int b) {
        return a / b;
    }
    static int compute(int x) {
        int y = x * 2;
        return divide(y,
                      x - x);
    }
    public static void main(String[] args) {
        System.out.println("start");
        System.out.println(compute(3));
    }
}
