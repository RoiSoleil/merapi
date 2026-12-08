public class IW {
    int size = 3;
    value class In {
        int z;
        In() { z = size + 1; }
    }
    public static void main(String[] args) {
        int k = 5;
        value class Loc {
            int w;
            Loc() { w = k * 2; }
        }
        System.out.println(new IW().new In().z + " " + new Loc().w);
    }
}
