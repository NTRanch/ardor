extends Node2D
## Root script for the throwaway T1 scene. Exported defaults are
## deliberately NOT the planted values: the builder sets the planted
## values so they are stored in main.tscn on disk, where the external
## gate battery reads its ground truth.

@export var planted_code: String = "DEFAULT-UNSET"
@export var planted_count: int = 0
@export var planted_ratio: float = 0.0
