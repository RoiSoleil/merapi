               package t4;
               class Test4 {
                   private int test1(Root<R2<Base>> r) {
                       return switch (r) {
                           case Root(R2(R1 _), R2(R1 _)) -> 0;
                           case Root(R2(R1 _), R2(R2 _)) -> 0;
                           case Root(R2(R2 _), R2(R1 _)) -> 0;
                           case Root(R2(R2 _), R2 _) -> 0;
                       };
                   }
                   private int test2(Root<R2<Base>> r) {
                       return switch (r) {
                           case Root(R2(R1 _), R2(R1 _)) -> 0;
                           case Root(R2(R2 _), R2(R1 _)) -> 0;
                           case Root(R2(R1 _), R2(R2 _)) -> 0;
                           case Root(R2 _,     R2(R2 _)) -> 0;
                       };
                   }
                   sealed interface Base {}
                   record R1() implements Base {}
                   record R2<T>(T b1) implements Base {}
                   record Root<T>(T b2, T b3) {}
               }
