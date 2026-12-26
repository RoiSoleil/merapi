module m1 { exports x; exports z to other; opens nopk; opens y; requires java.sql; requires transitive java.logging; }
