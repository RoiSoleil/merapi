public strictfp class Main {
    strictfp double half(double d) {
        return d / 2;
    }

    static double twice(double d) {
        return d * 2;
    }

    public static void main(String[] args) {
        System.out.println(new Main().half(3) + twice(1.5));
    }
}
