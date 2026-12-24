public class Main {
    static int count(int n) {
        int sum = 0;
        _:
        for (int i = 0; ; i++) {
            for (int j = 0; j < 3; j++) {
                if (j == 2) continue _;
                if (i == n) break _;
                sum += j + i;
            }
        }
        return sum;
    }

    public static void main(String[] args) {
        System.out.println(count(4));
        _: {
            if (args.length == 0) break _;
            System.out.println("no");
        }
    }
}
