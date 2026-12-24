public class Main {
    record Box<X>(X x) {
    }

    static int sum(Box<? extends int[]> box) {
        int total = 0;
        if (box instanceof Box(var values)) {
            for (int value : values) {
                total += value;
            }
        }
        return total;
    }

    static int length(Box<? extends int[]> box) {
        return switch (box) {
            case Box(var values) -> values.length;
        };
    }

    static <Q> Q first(Box<? extends Q[]> box) {
        return switch (box) {
            case Box(var values) -> values[0];
        };
    }

    public static void main(String[] args) {
        Box<int[]> box = new Box<>(new int[] {3, 4});
        System.out.println(sum(box) + " " + length(box));
        System.out.println(first(new Box<>(new String[] {"a", "b"})));
    }
}
