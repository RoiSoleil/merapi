public class Main {
    enum Color {
        RED,
        GREEN {
            int rank(Color other) {
                switch (other) {
                    case GREEN:
                        return 10;
                    case BLUE:
                        return 20;
                    default:
                        return new Object() {
                            int nested(Color c) {
                                return switch (c) {
                                    case RED -> 1;
                                    default -> 2;
                                };
                            }
                        }.nested(other);
                }
            }
        },
        BLUE;

        int rank(Color other) {
            return switch (other) {
                case RED -> 100;
                default -> 200;
            };
        }
    }

    public static void main(String[] args) {
        for (Color a : Color.values()) {
            for (Color b : Color.values()) {
                System.out.print(a.rank(b) + " ");
            }
        }
        System.out.println();
        BodyHide.main(args);
        HideOther.main(args);
    }
}
