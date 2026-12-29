               package t1;
               class Test1 {
                   private int test(Root r) {
                       return switch (r) {
                           case Root(R1 _, _, _) -> 0;
                           case Root(R2 _, R1 _, _) -> 0;
                           case Root(R2 _, R2 _, R1 _) -> 0;
                           case Root(R2 _, R2(R1 _, R1 _), R2(R1 _, R1 _)) -> 0;
                           case Root(R2 _, R2(R1 _, R1 _), R2(R1 _, R2 _)) -> 0;
                           case Root(R2 _, R2(R1 _, R1 _), R2(R2 _, R1 _)) -> 0;
                           case Root(R2 _, R2(R1 _, R1 _), R2(R2 _, R2 _)) -> 0;
                           case Root(R2 _, R2(R1 _, R2 _), R2(R1 _, R1 _)) -> 0;
                           case Root(R2 _, R2(R1 _, R2 _), R2(R1 _, R2 _)) -> 0;
                           case Root(R2 _, R2(R1 _, R2 _), R2(R2 _, R1 _)) -> 0;
                           case Root(R2 _, R2(R1 _, R2 _), R2(R2 _, R2 _)) -> 0;
                           case Root(R2 _, R2(R2 _, R1 _), R2(R1 _, R1 _)) -> 0;
                           case Root(R2 _, R2(R2 _, R1 _), R2(R1 _, R2 _)) -> 0;
                           case Root(R2 _, R2(R2 _, R1 _), R2(R2 _, R1 _)) -> 0;
                           case Root(R2 _, R2(R2 _, R1 _), R2(R2 _, R2 _)) -> 0;
                           case Root(R2 _, R2(R2 _, R2 _), R2(R1 _, R1 _)) -> 0;
                           case Root(R2 _, R2(R2 _, R2 _), R2(R1 _, R2 _)) -> 0;
                           case Root(R2 _, R2(R2 _, R2 _), R2(R2 _, R1 _)) -> 0;
                           case Root(R2 _, R2(R2 _, R2 _), R2 _) -> 0; //functionally equivalent to: Root(R2 _, R2(R2 _, R2 _), R2(R2 _, R2 _))
                       };
                   }
                   sealed interface Base {}
                   record R1() implements Base {}
                   record R2(Base b1, Base b2) implements Base {}
                   record Root(Base b1, Base b2, Base b3) {}
               }
