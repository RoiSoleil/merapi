import java.util.function.*;

class Main {
    interface F { int m(int[] a, int b, int[][] c); }

    Function<String[], String> a = (var x[]) -> "";
    Function<String[][], String> b = (final var x[][]) -> "";
    BiFunction<String[], String, String> c = (@Deprecated var x [], var y) -> "";
    F d = (var x[], var y, var z[][]) -> 1;
    F e = (var[] x[], var y, var z) -> 1;
    F f = (var x[], int y, var z[]) -> 1;
    F g = (int[] x, int y, int z[][]) -> 1;
}
