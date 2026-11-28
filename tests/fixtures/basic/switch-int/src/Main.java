public class Main {
    static final int THREE = 3;

    static String dense(int x) {
        String r;
        switch (x) {
            case 1:
                r = "one";
                break;
            case 2:
                r = "two";
                break;
            case THREE:
                r = "three";
                break;
            case 4:
            case 5:
                r = "four-five";
                break;
            default:
                r = "other";
        }
        return r;
    }

    static int sparse(int x) {
        switch (x) {
            case -1000000:
                return 1;
            case 7:
                return 2;
            case 1 << 20:
                return 3;
            case Integer.MAX_VALUE:
                return 4;
            case Integer.MIN_VALUE:
                return 5;
        }
        return 0;
    }

    static int fallthrough(int x) {
        int acc = 0;
        switch (x) {
            case 0:
                acc += 1;
            case 1:
                acc += 10;
            case 2:
                acc += 100;
                break;
            case 3:
                acc += 1000;
        }
        return acc;
    }

    static String chars(char c) {
        switch (c) {
            case 'a':
            case 'e':
            case 'i':
            case 'o':
            case 'u':
                return "vowel";
            case ' ':
                return "space";
            default:
                return "consonant";
        }
    }

    static int bytes(byte b, short s) {
        int r = 0;
        switch (b) {
            case -128: r += 1; break;
            case 127: r += 2; break;
        }
        switch (s) {
            case 1000: r += 10; break;
            case -1000: r += 20; break;
        }
        return r;
    }

    static String arrows(int x) {
        String s = "?";
        switch (x) {
            case 1, 2 -> s = "small";
            case 3 -> {
                s = "three";
            }
            case 4 -> throw new IllegalArgumentException("four");
            default -> s = "big";
        }
        return s;
    }

    static int boxed(Integer i, Character c) {
        int r = 0;
        switch (i) {
            case 1: r = 10; break;
            case 2: r = 20; break;
            default: r = -1;
        }
        switch (c) {
            case 'x': r += 1; break;
        }
        return r;
    }

    static int defaultFirst(int x) {
        switch (x) {
            default:
                return -1;
            case 1:
                return 1;
            case 9:
                return 9;
        }
    }

    static int loopSwitch() {
        int total = 0;
        outer:
        for (int i = 0; i < 10; i++) {
            switch (i % 4) {
                case 0:
                    continue;
                case 1:
                    total += i;
                    break;
                case 2:
                    if (i > 7) {
                        break outer;
                    }
                    total += 100;
                    break;
                default:
                    total -= 1;
            }
            total += 1000;
        }
        return total;
    }

    static int localInCase(int x) {
        switch (x) {
            case 1:
                int y = 5;
                return y;
            case 2:
                y = 7;
                return y * 2;
        }
        switch (x) {
        }
        return 0;
    }

    public static void main(String[] args) {
        for (int i = 0; i < 7; i++) {
            System.out.println(dense(i) + " " + sparse(i) + " " + fallthrough(i));
        }
        System.out.println(sparse(-1000000) + " " + sparse(1 << 20) + " " + sparse(Integer.MAX_VALUE) + " " + sparse(Integer.MIN_VALUE));
        System.out.println(chars('a') + chars('z') + chars(' '));
        System.out.println(bytes((byte) -128, (short) -1000) + " " + bytes((byte) 127, (short) 1000));
        for (int i = 0; i < 6; i++) {
            try {
                System.out.println(arrows(i));
            } catch (IllegalArgumentException e) {
                System.out.println("iae " + e.getMessage());
            }
        }
        System.out.println(boxed(1, 'x') + " " + boxed(5, 'y'));
        System.out.println(defaultFirst(1) + " " + defaultFirst(5) + " " + defaultFirst(9));
        System.out.println(loopSwitch());
        System.out.println(localInCase(1) + localInCase(2) + localInCase(3));
    }
}
