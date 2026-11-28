package p;

public class Outer {
    public static int f(Color c) {
        switch (c) {
            case RED:
                return 1;
            default:
                return 2;
        }
    }

    public static void main(String[] args) {
        System.out.println(f(Color.GREEN) + " " + f(Color.RED) + " " + new Outer$1());
    }
}
