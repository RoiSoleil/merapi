               package t3;
               class Test3 {
                   private int test1(Root r) {
                       return switch (r) {
                           case Root(R2(R1 _), R2(R1 _)) -> 0;
                           case Root(R2(R1 _), R2(R2 _)) -> 0;
                           case Root(R2(R2 _), R2(R1 _)) -> 0;
                           case Root(R2(R2 _), R2 _) -> 0;
                       };
                   }
                   private int test2(Root r) {
                       return switch (r) {
                           case Root(R2(R1 _), R2(R1 _)) -> 0;
                           case Root(R2(R2 _), R2(R1 _)) -> 0;
                           case Root(R2(R1 _), R2(R2 _)) -> 0;
                           case Root(R2 _,     R2(R2 _)) -> 0;
                       };
                   }
                   sealed interface Base {}
                   record R1() implements Base {}
                   record R2(Base b1) implements Base {}
                   record Root(R2 b2, R2 b3) {}
               }
